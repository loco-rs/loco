//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models. Ten tables of SPEC 2.
//! No database default on a timestamp (CONVENTIONS section 2): the writer always supplies it.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::types::Date;
use rust_decimal::Decimal;

const DEVICES: [&str; 5] = ["desktop", "mobile", "tablet", "bot", "unknown"];

pub struct CreateAnalytics;

impl Change for CreateAnalytics {
    fn change(&self, s: &mut Schema) {
        s.create_table("properties", |t| {
            t.id();
            t.string("domain").limit(253);
            t.string("name").limit(100);
            t.string("time_zone").limit(64).default("UTC");
            t.string("currency").limit(3).default("USD");
            t.integer("retention_days").null();
            t.boolean("public").default(false);
            t.timestamp("archived_at").null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("domain");
        });
        s.create_table("visitors", |t| {
            t.id();
            t.bigint("property_id");
            t.string("anonymous_id").limit(36);
            t.timestamp("first_seen_at");
            t.timestamp("last_seen_at");
            t.string("country_code").limit(2).null();
            t.string("region").limit(100).null();
            t.string("city").limit(100).null();
            t.enum_text("device", DEVICES).default("unknown");
            t.string("browser").limit(50).null();
            t.string("os").limit(50).null();
            t.double("screen_scale").null();
            t.integer("visits_count").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique(&["property_id", "anonymous_id"][..]);
            t.foreign_key("properties")
                .column("property_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("visits", |t| {
            t.id();
            t.bigint("property_id");
            t.bigint("visitor_id");
            t.timestamp("started_at");
            t.timestamp("ended_at").null();
            t.string("landing_path").limit(2048);
            t.string("exit_path").limit(2048).null();
            t.string("referrer_host").limit(253).null();
            t.string("utm_source").limit(255).null();
            t.string("utm_medium").limit(255).null();
            t.string("utm_campaign").limit(255).null();
            t.string("utm_term").limit(255).null();
            t.string("utm_content").limit(255).null();
            t.integer("pageviews").default(0);
            t.integer("events_count").default(0);
            t.integer("duration_s").null();
            t.boolean("bounced").null();
            t.decimal("revenue", 14, 4).default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.index(&["property_id", "started_at", "id"][..]);
            t.index("visitor_id");
            t.foreign_key("properties")
                .column("property_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("visitors")
                .column("visitor_id")
                .on_delete(OnDelete::Cascade);
        });
        // wide, append-only, no foreign keys (SPEC 2.4)
        s.create_table("events", |t| {
            t.id();
            t.bigint("property_id");
            t.bigint("visit_id");
            t.bigint("visitor_id");
            t.string("name").limit(100);
            t.timestamp("occurred_at");
            t.date("occurred_on");
            t.timestamp("received_at");
            t.string("path").limit(2048);
            t.string("query_string").limit(2048).null();
            t.string("title").limit(500).null();
            t.string("referrer_url").limit(2048).null();
            t.string("referrer_host").limit(253).null();
            t.string("utm_source").limit(255).null();
            t.string("utm_medium").limit(255).null();
            t.string("utm_campaign").limit(255).null();
            t.string("country_code").limit(2).null();
            t.enum_text("device", DEVICES).default("unknown");
            t.string("browser").limit(50).null();
            t.string("browser_version").limit(20).null();
            t.string("os").limit(50).null();
            t.string("os_version").limit(20).null();
            t.small_integer("screen_width").null();
            t.small_integer("screen_height").null();
            t.small_integer("viewport_width").null();
            t.integer("duration_ms").null();
            t.small_integer("scroll_depth").null();
            t.decimal("revenue", 14, 4).null();
            t.bigint("value_int").null();
            t.jsonb("properties").null();
            t.boolean("is_bot").default(false);
            t.index(&["property_id", "occurred_at", "id"][..]);
            t.index(&["visit_id", "occurred_at", "id"][..]);
            t.index(&["property_id", "name", "occurred_at"][..]);
        });
        s.create_table("daily_rollups", |t| {
            t.bigint("property_id");
            t.date("day");
            t.enum_text(
                "metric",
                ["pageviews", "visits", "visitors", "events", "revenue"],
            );
            t.string("dimension").limit(300).default("");
            t.bigint("value");
            t.timestamp("updated_at");
            t.primary_key(&["property_id", "day", "metric", "dimension"][..]);
            t.foreign_key("properties")
                .column("property_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("goals", |t| {
            t.id();
            t.bigint("property_id");
            t.enum_text("kind", ["pageview", "event"]);
            t.string("path_pattern").limit(2048).null();
            t.string("event_name").limit(100).null();
            t.string("display_name").limit(100);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("properties").column("property_id").on_delete(OnDelete::Cascade);
            t.check_constraint(
                "chk_goals_kind",
                "(kind = 'pageview' AND path_pattern IS NOT NULL AND event_name IS NULL) OR (kind = 'event' AND event_name IS NOT NULL AND path_pattern IS NULL)",
            );
        });
        s.create_table("goal_conversions", |t| {
            t.id();
            t.bigint("goal_id");
            t.bigint("visit_id");
            t.timestamp("converted_at");
            t.decimal("revenue", 14, 4).null();
            t.unique(&["goal_id", "visit_id"][..]);
            t.foreign_key("goals")
                .column("goal_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("visits")
                .column("visit_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("funnels", |t| {
            t.id();
            t.bigint("property_id");
            t.string("name").limit(100);
            t.integer("window_minutes").default(30);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("properties")
                .column("property_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("funnel_steps", |t| {
            t.id();
            t.bigint("funnel_id");
            t.integer("position");
            t.bigint("goal_id");
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique(&["funnel_id", "position"][..]);
            t.foreign_key("funnels")
                .column("funnel_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("goals")
                .column("goal_id")
                .on_delete(OnDelete::Restrict);
        });
        s.create_table("import_jobs", |t| {
            t.id();
            t.bigint("property_id");
            t.enum_text("source", ["csv", "ga4", "legacy"]);
            t.enum_text("status", ["queued", "running", "failed", "completed"])
                .default("queued");
            t.integer("total_rows").null();
            t.integer("imported_rows").default(0);
            t.string("cursor").limit(255).null();
            t.text("error").null();
            t.timestamp("started_at").null();
            t.timestamp("finished_at").null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("properties")
                .column("property_id")
                .on_delete(OnDelete::Cascade);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_analytics", CreateAnalytics),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Property {
    pub id: Id<Property>,
    pub domain: String,
    pub name: String,
    pub time_zone: String,
    pub currency: String,
    pub retention_days: Option<i32>,
    pub public: bool,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Visitor {
    pub id: Id<Visitor>,
    pub property_id: i64,
    pub anonymous_id: String,
    pub first_seen_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub country_code: Option<String>,
    pub device: String,
    pub screen_scale: Option<f64>,
    pub visits_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Visit {
    pub id: Id<Visit>,
    pub property_id: i64,
    pub visitor_id: Id<Visitor>,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub landing_path: String,
    pub exit_path: Option<String>,
    pub referrer_host: Option<String>,
    pub utm_source: Option<String>,
    pub utm_medium: Option<String>,
    pub utm_campaign: Option<String>,
    pub pageviews: i32,
    pub events_count: i32,
    pub duration_s: Option<i32>,
    pub bounced: Option<bool>,
    pub revenue: Decimal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Event {
    pub id: Id<Event>,
    pub property_id: i64,
    pub visit_id: Id<Visit>,
    pub visitor_id: Id<Visitor>,
    pub name: String,
    pub occurred_at: Timestamp,
    pub occurred_on: Date,
    pub received_at: Timestamp,
    pub path: String,
    pub query_string: Option<String>,
    pub title: Option<String>,
    pub referrer_url: Option<String>,
    pub referrer_host: Option<String>,
    pub utm_source: Option<String>,
    pub utm_medium: Option<String>,
    pub utm_campaign: Option<String>,
    pub country_code: Option<String>,
    pub device: String,
    pub browser: Option<String>,
    pub browser_version: Option<String>,
    pub os: Option<String>,
    pub os_version: Option<String>,
    pub screen_width: Option<i16>,
    pub screen_height: Option<i16>,
    pub viewport_width: Option<i16>,
    pub duration_ms: Option<i32>,
    pub scroll_depth: Option<i16>,
    pub revenue: Option<Decimal>,
    pub value_int: Option<i64>,
    pub properties: Option<Json<serde_json::Value>>,
    pub is_bot: bool,
}

#[model(table_name = "daily_rollups", primary_key = (property_id, day, metric, dimension))]
pub struct Rollup {
    pub property_id: i64,
    pub day: Date,
    pub metric: String,
    pub dimension: String,
    pub value: i64,
    pub updated_at: Timestamp,
}

#[model]
pub struct Goal {
    pub id: Id<Goal>,
    pub property_id: i64,
    pub kind: String,
    pub path_pattern: Option<String>,
    pub event_name: Option<String>,
    pub display_name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct GoalConversion {
    pub id: Id<GoalConversion>,
    pub goal_id: i64,
    pub visit_id: Id<Visit>,
    pub converted_at: Timestamp,
    pub revenue: Option<Decimal>,
}

#[model]
pub struct Funnel {
    pub id: Id<Funnel>,
    pub property_id: i64,
    pub name: String,
    pub window_minutes: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct FunnelStep {
    pub id: Id<FunnelStep>,
    pub funnel_id: i64,
    pub position: i32,
    pub goal_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ImportJob {
    pub id: Id<ImportJob>,
    pub property_id: i64,
    pub source: String,
    pub status: String,
    pub total_rows: Option<i32>,
    pub imported_rows: i32,
    pub cursor: Option<String>,
    pub error: Option<String>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
