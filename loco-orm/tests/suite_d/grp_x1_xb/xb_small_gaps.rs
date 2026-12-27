//! Behaviour of Rails that has no test of its own in the ported files: the validation context of an
//! owner's children, `raw_connection` of one connection, the size of a batch walk, the tasks of a
//! registered adapter, the association of a proxy, and polymorphic targets by record.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{AdapterTask, DatabaseTasks, DbConfig, TaskFuture};
use loco_orm::prelude::*;
use loco_orm::validate::Context;
use loco_orm::write::Graph;
use std::sync::{Arc, Mutex};

#[model(table_name = "sg_owners")]
#[has_many(pets: Pet)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: Option<String>,
}

#[model(table_name = "sg_pets")]
#[belongs_to(owner: Owner)]
#[has_and_belongs_to_many(tags: Tag, join_table = "sg_pets_tags", foreign_key = "pet_id", association_foreign_key = "tag_id")]
pub struct Pet {
    pub id: Id<Pet>,
    pub owner_id: Option<Id<Owner>>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "sg_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
}

#[model(table_name = "sg_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Owner, Tag)]
    pub subject: Option<NoteSubject>,
}

#[model(table_name = "sg_details")]
#[belongs_to(note: Note)]
#[has_one(tag: Tag, through = note, source = subject, source_type = Tag)]
pub struct Detail {
    pub id: Id<Detail>,
    pub note_id: Option<Id<Note>>,
}

async fn databases(schema: &str) -> Vec<Db> {
    let dbs = crate::common::dbs(schema).await;
    for db in &dbs {
        let key = if db.dialect() == loco_orm::Dialect::Postgres {
            "bigserial primary key"
        } else {
            "integer primary key"
        };
        for table in [
            format!("sg_owners (id {key}, name text)"),
            format!("sg_pets (id {key}, owner_id bigint, name text)"),
            format!("sg_tags (id {key}, name text)"),
            "sg_pets_tags (pet_id bigint, tag_id bigint)".to_owned(),
            format!("sg_notes (id {key}, subject_type text, subject_id bigint)"),
            format!("sg_details (id {key}, note_id bigint)"),
        ] {
            loco_orm::raw::execute(&format!("create table {table}"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    dbs
}

/// `validates_associated :pets, on: :create` runs for a new owner, `on: :update` for a stored one.
#[tokio::test]
async fn children_are_validated_in_the_context_of_their_owner() {
    for db in databases("sg_context").await {
        let nameless = [Pet {
            id: Id::new(1),
            owner_id: None,
            name: None,
        }];
        let pets = |context| Owner::pets.holding(&nameless).on(context);
        let new = Owner::new();
        assert!(new.validate_children(pets(Context::Create)).is_err());
        assert!(new.validate_children(pets(Context::Update)).is_ok());
        let stored = Owner::new().create().on(&db).await.unwrap();
        assert!(stored.valid_with(pets(Context::Update)).is_err());
        assert!(stored.valid_with(pets(Context::Create)).is_ok());
    }
}

/// `connection.raw_connection` makes the blocks of that connection eager, until it is given back.
#[tokio::test]
async fn the_raw_connection_of_one_connection_makes_its_blocks_eager() {
    async fn began(conn: &loco_orm::Connection) -> bool {
        conn.transaction(async |c| Ok(c.raw_transaction_open().await))
            .await
            .unwrap()
    }
    for db in databases("sg_raw").await {
        let conn = db.acquire().await.unwrap();
        assert!(!began(&conn).await);
        let raw = conn.raw_connection().await.unwrap();
        assert_eq!(
            raw.execute("insert into sg_tags (name) values ('a')")
                .await
                .unwrap(),
            1
        );
        assert!(began(&conn).await);
        drop(conn);
        assert!(!began(&db.acquire().await.unwrap()).await);
    }
}

#[tokio::test]
async fn a_batch_walk_knows_its_size() {
    for db in databases("sg_batches").await {
        for n in 0..5 {
            let name = (n % 2 == 0).then(|| format!("t{n}"));
            Tag::new()
                .set(Tag::name, name)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let walk = |of| Tag::query().batch_size(of).in_batches();
        assert_eq!(walk(2).batch_count().on(&db).await.unwrap(), 3);
        assert_eq!(walk(5).batch_count().on(&db).await.unwrap(), 1);
        assert_eq!(
            walk(2)
                .start(2)
                .finish(4)
                .record_count()
                .on(&db)
                .await
                .unwrap(),
            3
        );
        let limited = Tag::query().limit(3).batch_size(2).in_batches();
        assert_eq!(limited.batch_count().on(&db).await.unwrap(), 2);
        let none = Tag::filter(Tag::name.eq("zz")).in_batches();
        assert_eq!(none.batch_count().on(&db).await.unwrap(), 0);
    }
}

#[derive(Debug, Default, Clone)]
struct Recorded(Arc<Mutex<Vec<String>>>);

impl Recorded {
    fn note(&self, call: &str, config: &DbConfig) -> TaskFuture<'_, ()> {
        let text = format!("{call} {}", config.name);
        self.0.lock().unwrap().push(text);
        Box::pin(async { Ok(()) })
    }
}

impl AdapterTask for Recorded {
    fn create<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        self.note("create", config)
    }
    fn drop_db<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        self.note("drop", config)
    }
}

/// `create_all` and `drop_all` ask the task of each database's adapter.
#[tokio::test]
async fn a_registered_adapter_creates_and_drops_its_databases() {
    let dir = std::env::temp_dir().join(format!("sg_tasks_{}", std::process::id()));
    let file = dir.join("own.sqlite3");
    let configs = [
        DbConfig::named("custom", "custom://localhost/one"),
        DbConfig::named("remote", "custom://db.example.com/two"),
        DbConfig::named("own", &format!("sqlite://{}", file.display())),
    ];
    let recorded = Recorded::default();
    let tasks = DatabaseTasks::new("db").register_task("custom", Arc::new(recorded.clone()));
    let made = tasks.create_all_with(&configs).await.unwrap();
    assert_eq!(made.done, ["custom", "own"]);
    assert_eq!(made.warnings.len(), 1);
    assert!(file.exists());
    let gone = tasks.drop_all_with(&configs).await.unwrap();
    assert_eq!(gone.done, ["custom", "own"]);
    assert!(!file.exists());
    assert_eq!(
        *recorded.0.lock().unwrap(),
        ["create custom", "drop custom"]
    );
    std::fs::remove_dir(&dir).unwrap();
}

#[tokio::test]
async fn a_many_to_many_proxy_answers_its_association() {
    for db in databases("sg_proxy").await {
        let one = Pet::new()
            .set(Pet::name, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        let two = Pet::new()
            .set(Pet::name, "b")
            .create()
            .on(&db)
            .await
            .unwrap();
        let tags = one.assoc(Pet::tags);
        assert!(tags.proxy_association() == tags);
        assert!(tags.proxy_association() != two.assoc(Pet::tags));
        assert_eq!(tags.owner().id, one.id);
    }
}

/// `where(owner: owner)`, `where(subject: tag)`, and an unsaved record assigned to a polymorphic
/// `belongs_to`, which the save writes first.
#[tokio::test]
async fn a_reference_takes_a_record() {
    for db in databases("sg_record").await {
        let owner = Owner::new().create().on(&db).await.unwrap();
        for owner_id in [Some(owner.id), None] {
            let pet = Pet::new().set(Pet::name, "x").set(Pet::owner_id, owner_id);
            pet.create().on(&db).await.unwrap();
        }
        let of_owner = Pet::filter(Pet::owner.is(&owner).unwrap());
        assert_eq!(of_owner.count().on(&db).await.unwrap(), 1);

        let note = Graph::create(Note::new())
            .belongs_to_morph(
                Note::subject,
                Graph::create(Tag::new().set(Tag::name, "new")),
            )
            .save()
            .on(&db)
            .await
            .unwrap();
        let tag = Tag::find_by(Tag::name.eq("new"))
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(note.subject, Some(NoteSubject::Tag(id)) if id == tag.id));
        let about = Note::filter(Note::subject.eq(tag.id));
        assert_eq!(about.count().on(&db).await.unwrap(), 1);
    }
}

/// `Detail.new(tag: tag)` with `has_one :tag, through: :note, source: :subject, source_type: "Tag"`.
#[tokio::test]
async fn a_has_one_through_a_polymorphic_source_builds_its_join_record() {
    for db in databases("sg_through").await {
        let detail = Graph::create(Detail::new())
            .through_parent(Detail::tag, Graph::create(Tag::new().set(Tag::name, "t")))
            .save()
            .on(&db)
            .await
            .unwrap();
        let note = Note::find(detail.note_id.unwrap()).on(&db).await.unwrap();
        let tag = Tag::query().first().on(&db).await.unwrap().unwrap();
        assert!(matches!(note.subject, Some(NoteSubject::Tag(id)) if id == tag.id));
    }
}

/// The order terms of a query as the select list of its `SELECT DISTINCT`.
#[test]
fn typed_orders_join_a_distinct_select_list() {
    let orders = (Tag::name.desc().nulls_last(), Tag::id.asc());
    assert_eq!(
        loco_orm::pg::columns_for_distinct_by::<Tag, _>("x", orders).unwrap(),
        r#""sg_tags"."name" AS alias_0, "sg_tags"."id" AS alias_1, x"#
    );
}
