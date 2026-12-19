//! Multidb steps MD01..MD08. Every step is portable. Databases: the run's own (writing, default shard), its lagging
//! replica, shard `one` and its replica. The replica and shard databases are made by `prepare`.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Base, ConnectOptions, Registry, Role, Scope, ShardKey};
use serde_json::{json, Value};

use crate::schema::Widget;

pub static URL: OnceLock<String> = OnceLock::new();
static REGISTRY: OnceLock<Registry> = OnceLock::new();

const PRIMARY: Base = Base("primary");
const ONE: ShardKey = ShardKey("one");

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("MD01", |db| Box::pin(md01(db))),
    ("MD02", |db| Box::pin(md02(db))),
    ("MD03", |db| Box::pin(md03(db))),
    ("MD04", |db| Box::pin(md04(db))),
    ("MD05", |db| Box::pin(md05(db))),
    ("MD06", |db| Box::pin(md06(db))),
    ("MD07", |db| Box::pin(md07(db))),
    ("MD08", |db| Box::pin(md08(db))),
];

pub fn install(_db: &Db) {}

/// The URL of the database called `name`: a file next to the run's temp directory, or a schema of the same database.
fn url_of(name: &str, dir: &std::path::Path) -> String {
    let main = URL.get().unwrap();
    if main.starts_with("postgres") {
        let sep = if main.contains('?') { '&' } else { '?' };
        format!("{main}{sep}options=-c%20search_path%3Dmdb_{name}")
    } else {
        format!("sqlite://{}/{name}.sqlite3?mode=rwc", dir.display())
    }
}

/// One extra database with the rows `names` (ids 1..).
async fn extra(admin: Option<&Db>, name: &str, dir: &std::path::Path, names: &[&str]) -> String {
    let url = url_of(name, dir);
    if let Some(admin) = admin {
        raw::execute(&format!("DROP SCHEMA IF EXISTS mdb_{name} CASCADE"))
            .run()
            .on(admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA mdb_{name}"))
            .run()
            .on(admin)
            .await
            .unwrap();
    }
    let db = Db::connect(&url).await.unwrap();
    let pk = if admin.is_some() {
        "bigserial PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    };
    raw::execute(&format!(
        "CREATE TABLE widgets (id {pk}, name varchar(20) NOT NULL)"
    ))
    .run()
    .on(&db)
    .await
    .unwrap();
    for n in names {
        Widget::new()
            .set(Widget::name, *n)
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    db.close().await;
    url
}

/// Make the replica and the shard databases and the registry the steps route through.
pub async fn prepare(main_url: &str) {
    let dir = std::env::temp_dir().join(format!("mdb_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let admin = if main_url.starts_with("postgres") {
        Some(Db::connect(main_url).await.unwrap())
    } else {
        None
    };
    let replica = extra(admin.as_ref(), "replica", &dir, &["a", "b"]).await;
    let one = extra(admin.as_ref(), "one", &dir, &["s1", "s2"]).await;
    let one_replica = extra(admin.as_ref(), "one_replica", &dir, &["s1"]).await;
    let primary = Db::connect_with(ConnectOptions::new(main_url.to_owned()).replica_url(replica))
        .await
        .unwrap();
    let shard_one = Db::connect_with(ConnectOptions::new(one).replica_url(one_replica))
        .await
        .unwrap();
    let registry = Registry::new()
        .connect(PRIMARY, ShardKey::DEFAULT, primary)
        .connect(PRIMARY, ONE, shard_one);
    REGISTRY.set(registry).ok();
}

fn registry() -> &'static Registry {
    REGISTRY.get().unwrap()
}

async fn names(scope: &Scope) -> Vec<String> {
    let routed = registry().route(PRIMARY, scope).unwrap();
    Widget::query()
        .order(Widget::id)
        .all()
        .on(&routed)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect()
}

/// The refusal as both sides print it: the error code and the message up to the SQL.
fn refusal(result: Result<Widget>) -> Value {
    match result {
        Ok(w) => json!({"refused": false, "name": w.name}),
        Err(e) => {
            json!({"refused": true, "kind": e.label(), "message": e.to_string().split(": ").next().unwrap_or("")})
        }
    }
}

async fn create(scope: &Scope, name: &str) -> Value {
    let routed = registry().route(PRIMARY, scope).unwrap();
    refusal(
        Widget::new()
            .set(Widget::name, name)
            .create()
            .on(&routed)
            .await,
    )
}

fn writing() -> Scope {
    Scope::new().role(Role::Writing).shard(ShardKey::DEFAULT)
}

/// MD01: the writing database and its lagging replica.
async fn md01(_db: &Db) -> Value {
    json!({"writing": names(&writing()).await, "reading": names(&writing().role(Role::Reading)).await})
}

/// MD02: a write in the reading role is `ReadOnlyError`, and nothing was written.
async fn md02(_db: &Db) -> Value {
    let read = writing().role(Role::Reading);
    let refused = create(&read, "r1").await;
    json!({"refused": refused, "reading": names(&read).await, "writing": names(&writing()).await})
}

/// MD03: `prevent_writes: true` (`while_preventing_writes`) in the writing role: reads work, writes are refused.
async fn md03(_db: &Db) -> Value {
    let prevented = writing().preventing_writes(true);
    let refused = create(&prevented, "p1").await;
    let seen = names(&prevented).await;
    let after = create(&writing(), "p2").await;
    json!({"refused": refused, "read": seen, "after": after})
}

/// MD04: reading then writing writes; prevention switched off inside prevention writes.
async fn md04(_db: &Db) -> Value {
    let reading = writing().role(Role::Reading);
    let back = reading.role(Role::Writing);
    let wrote = create(&back, "n1").await;
    let prevented = writing().preventing_writes(true);
    let allowed = prevented.preventing_writes(false);
    let inside = create(&allowed, "n2").await;
    let still = create(&prevented, "n3").await;
    json!({"writing_in_reading": wrote, "off_inside_prevention": inside, "outer_still_prevented": still, "names": names(&writing()).await})
}

/// MD05: shards: the default shard and `one`, each with a replica.
async fn md05(_db: &Db) -> Value {
    let one = Scope::new().role(Role::Writing).shard(ONE);
    let wrote = create(&one, "s3").await;
    json!({"default": names(&writing()).await, "one": names(&one).await, "one_reading": names(&one.role(Role::Reading)).await,
           "wrote_to_one": wrote, "reading_one_write": create(&one.role(Role::Reading), "s4").await})
}

/// MD06: the role, shard and prevention a block sees.
async fn md06(_db: &Db) -> Value {
    let mut seen = Vec::new();
    for scope in [
        writing(),
        writing().role(Role::Reading),
        writing().preventing_writes(true),
        Scope::new().role(Role::Writing).shard(ONE),
        Scope::new().role(Role::Reading).shard(ONE),
    ] {
        let routed = registry().route(PRIMARY, &scope).unwrap();
        let role = if routed.role() == Role::Writing {
            "writing"
        } else {
            "reading"
        };
        seen.push(json!({"role": role, "preventing_writes": routed.is_preventing_writes()}));
    }
    json!(seen)
}

/// MD07: the replica catches up: copy the primary's rows over and read them back through the reading role.
async fn md07(_db: &Db) -> Value {
    let rows = names(&writing()).await;
    let replica = registry()
        .route(PRIMARY, &writing().role(Role::Reading))
        .unwrap();
    let have: Vec<String> = names(&writing().role(Role::Reading)).await;
    // The replica is read-only to the app; the "replication" is a write to its own database.
    let own = Db::connect(&crate::steps::replica_url()).await.unwrap();
    for n in rows.iter().filter(|n| !have.contains(n)) {
        Widget::new()
            .set(Widget::name, n.as_str())
            .create()
            .on(&own)
            .await
            .unwrap();
    }
    own.close().await;
    let _ = replica;
    json!({"before": have, "after": names(&writing().role(Role::Reading)).await, "writing": rows})
}

fn replica_url() -> String {
    let dir = std::env::temp_dir().join(format!("mdb_{}", std::process::id()));
    url_of("replica", &dir)
}

/// MD08: the primary's table.
async fn md08(db: &Db) -> Value {
    let rows = Widget::query()
        .order(Widget::id)
        .all()
        .on(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|w| json!([w.id.into_inner(), w.name]))
        .collect::<Vec<_>>())
}
