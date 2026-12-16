//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAuditlog;

impl Change for CreateAuditlog {
    fn change(&self, s: &mut Schema) {
        s.create_table("streams", |t| {
            t.id();
            t.string("name").limit(64);
            t.string("kind").limit(16);
            t.unique("name");
        });
        s.create_table("events", |t| {
            t.id();
            t.big_integer("stream_id");
            t.integer("seq");
            t.string("kind").limit(16);
            t.jsonb("payload");
            t.big_integer("caused_by").null();
            t.string("actor").limit(32);
            t.timestamp("occurred_at");
            t.unique(&["stream_id", "seq"][..])
                .name("ux_events_stream_seq");
            t.index("occurred_at");
            t.index("caused_by");
            t.foreign_key("stream_id", "streams", "id");
            t.foreign_key("caused_by", "events", "id");
        });
        s.create_table("snapshots", |t| {
            t.big_integer("stream_id");
            t.big_integer("balance");
            t.integer("version");
            t.timestamp("updated_at");
            t.primary_key("stream_id");
            t.foreign_key("stream_id", "streams", "id");
        });
        // The log is append-only: the database refuses UPDATE and DELETE on events.
        s.on(Dialect::Sqlite, |s| {
            s.execute(
                "CREATE TRIGGER events_no_update BEFORE UPDATE ON events \
                 BEGIN SELECT RAISE(ABORT, 'events are append-only'); END",
            );
            s.execute(
                "CREATE TRIGGER events_no_delete BEFORE DELETE ON events \
                 BEGIN SELECT RAISE(ABORT, 'events are append-only'); END",
            );
        });
        s.on(Dialect::Postgres, |s| {
            s.execute(
                "CREATE FUNCTION events_append_only() RETURNS trigger AS $$ \
                 BEGIN RAISE EXCEPTION 'events are append-only'; END; $$ LANGUAGE plpgsql",
            );
            s.execute(
                "CREATE TRIGGER events_no_change BEFORE UPDATE OR DELETE ON events \
                 FOR EACH ROW EXECUTE FUNCTION events_append_only()",
            );
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_auditlog", CreateAuditlog),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(events: Event)]
pub struct Stream {
    pub id: Id<Stream>,
    pub name: String,
    pub kind: String,
}

#[model]
#[belongs_to(stream: Stream)]
pub struct Event {
    pub id: Id<Event>,
    pub stream_id: Id<Stream>,
    pub seq: i32,
    pub kind: String,
    pub payload: Json<serde_json::Value>,
    pub caused_by: Option<Id<Event>>,
    pub actor: String,
    pub occurred_at: Timestamp,
}

#[model]
#[belongs_to(stream: Stream)]
pub struct Snapshot {
    #[primary_key]
    pub stream_id: Id<Stream>,
    pub balance: i64,
    pub version: i32,
    pub updated_at: Timestamp,
}

/// The shape of the causation CTEs: an event, the event that caused it, the event the walk
/// started from (`root`) and how many hops away it is.
#[model(table_name = "chain")]
pub struct Chain {
    pub id: Id<Event>,
    pub caused_by: Option<Id<Event>>,
    pub root: Id<Event>,
    pub depth: i32,
}

/// The shape of the "newest event per stream" derived table.
#[model(table_name = "ranked")]
pub struct Ranked {
    pub id: Id<Event>,
    pub stream: Id<Stream>,
    pub rn: i64,
}
