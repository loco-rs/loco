//! No `Debug` output shows a value that `filter_attributes` hides, a refused value, a key or a password.
use std::future::IntoFuture;
use std::sync::{Arc, Mutex};

use loco_orm::attributes::{Attribute, Typed};
use loco_orm::crypto::Key;
use loco_orm::database_url::{
    AdapterRegistry, ConfigsFor, DatabaseConfigs, DatabaseUrl, DbConsoleOptions,
};
use loco_orm::encryption::EncryptionConfig;
use loco_orm::exec::{ExplainBind, ExplainPayload, ExplainRegistry};
use loco_orm::filter::{set_default, AttrFilter};
use loco_orm::key_provider::StaticKeyProvider;
use loco_orm::migrate::DbConfig;
use loco_orm::structure::{StructureDump, StructureLoad};
use loco_orm::types::{StringAttr, Value};
use loco_orm::{raw, Error};

use super::support::{alone, Log};
use super::*;

const SECRET: &str = "s3cret";

#[model(table_name = "own_shown_users", params)]
#[has_many(cards: Card, foreign_key = user_id, after_add = seen)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    #[validate(length(maximum = 6))]
    pub token: Option<String>,
    #[transient]
    pub token_confirmation: Option<String>,
}

#[model(table_name = "own_shown_cards")]
#[belongs_to(user: User)]
pub struct Card {
    pub id: Id<Card>,
    pub user_id: Id<User>,
    pub token: Option<String>,
}

#[model(table_name = "own_shown_users", filter_attributes = [])]
pub struct Open {
    pub id: Id<Open>,
    pub token: Option<String>,
}

#[model(table_name = "own_shown_users")]
pub struct Free {
    pub id: Id<Free>,
    pub name: String,
    pub token: Option<String>,
}

static MEMBERS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn seen(_user: loco_orm::Owner<'_, User>, card: loco_orm::Member<'_, Card>) -> Result<()> {
    MEMBERS.lock().unwrap().push(format!("{card:?}"));
    Ok(())
}

fn hidden(what: &str, shown: &impl std::fmt::Debug) {
    for shown in [format!("{shown:?}"), format!("{shown:#?}")] {
        assert!(!shown.contains(SECRET), "{what}: {shown}");
    }
}

async fn tables(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(
            &db,
            &format!("CREATE TABLE own_shown_users (id {key}, name text NOT NULL, token text)"),
        )
        .await;
        run(
            &db,
            &format!(
                "CREATE TABLE own_shown_cards (id {key}, user_id bigint NOT NULL, token text)"
            ),
        )
        .await;
        out.push(db);
    }
    out
}

/// What is told of statements and rows, with `token` in the process-wide default filters.
#[tokio::test]
async fn no_debug_shows_a_filtered_value() {
    if !alone("OWN_SHOWN", "1") {
        return;
    }
    let _default = set_default([AttrFilter::name_contains("token")]);
    for db in tables("own_qb_shown").await {
        let events = Arc::new(Mutex::new(Vec::new()));
        let to = events.clone();
        db.on_statement(move |event| to.lock().unwrap().push(format!("{event:?} {event:#?}")));
        let registry = Arc::new(ExplainRegistry::new());
        db.collect_explainable(&registry);
        registry.set_collect(true);

        let new = User::new().set(User::name, "Ann").set(User::token, SECRET);
        let mut user = new.create().on(&db).await.unwrap();
        user.token_confirmation = Some(SECRET.to_owned());
        hidden("a record", &user);
        hidden("a list", &vec![user.clone()]);
        let cards = user.assoc(User::cards);
        let card = cards.create(Card::new().set(Card::token, SECRET));
        card.on(&db).await.unwrap();
        hidden("a member", &*MEMBERS.lock().unwrap());

        db.cached(async |cached| {
            let hits = Arc::new(Mutex::new(Vec::new()));
            let to = hits.clone();
            cached.on_hit(move |hit| to.lock().unwrap().push(format!("{hit:?}")));
            for _ in 0..2 {
                User::filter(User::token.eq(SECRET))
                    .all()
                    .on(cached)
                    .await
                    .unwrap();
            }
            assert_eq!(hits.lock().unwrap().len(), 1);
            hidden("a cache hit", &*hits.lock().unwrap());
        })
        .await;
        assert!(events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("[FILTERED]")));
        hidden("a statement event", &*events.lock().unwrap());
        assert!(!registry.queries().is_empty());
        hidden("an explain registry", &registry);

        let loaded = User::query()
            .includes(User::cards)
            .all()
            .on(&db)
            .await
            .unwrap();
        hidden("loaded relations", &loaded);
        let mark = if db.dialect() == Dialect::Postgres {
            "$1"
        } else {
            "?"
        };
        let sql = format!("SELECT * FROM own_shown_users WHERE token = {mark}");
        let query = raw::exec_query(&sql).bind(SECRET.to_owned());
        hidden("a raw query", &query);
        let rows = query.run().on(&db).await.unwrap();
        hidden("a result", &rows);
        hidden("a result row", &rows.iter().next());
        db.close().await;
    }
    hidden(
        "a raw statement",
        &raw::execute("UPDATE u SET token = ?").bind(SECRET.to_owned()),
    );
    hidden(
        "a raw insert",
        &raw::insert("INSERT INTO u (token) VALUES (?)").bind(SECRET.to_owned()),
    );
    hidden(
        "a raw condition",
        &raw::condition("token = ?").bind(SECRET.to_owned()),
    );
    hidden(
        "a raw condition",
        &raw::condition("token IN (?)").bind_list([SECRET.to_owned()]),
    );
    hidden(
        "a raw condition",
        &raw::condition("token = :t").bind_named("t", SECRET.to_owned()),
    );
    let select = User::filter(User::token.eq(SECRET)).select(User::id);
    hidden("a common table", &select.to_cte("c").unwrap());
    let secret = || Value::Text(SECRET.to_owned());
    hidden("an explain bind", &ExplainBind::new("token", secret()));
    let payload = ExplainPayload {
        name: None,
        sql: "SELECT * FROM u WHERE token = $1",
        binds: &[secret()],
        failed: false,
    };
    hidden("an explain payload", &payload);
    let params: <User as loco_orm::__private::NestedModel>::Params =
        serde_json::from_value(serde_json::json!({"name": "Ann", "token": SECRET})).unwrap();
    hidden("nested params", &params);
    let attribute = Attribute::from_user(
        "token",
        SECRET,
        Arc::new(Typed::<StringAttr<{ usize::MAX }>>::new()),
    );
    hidden("an attribute", &attribute);
}

/// The names whose values the SQL log hides (Loco's `logger.filter_parameters`) are hidden in a record too, as
/// `filter_parameters` is part of `filter_attributes` in a Rails application. A model's own list replaces them.
#[tokio::test]
async fn a_name_the_log_hides_is_hidden_in_a_record() {
    if !alone("OWN_SHOWN_MASK", "1") {
        return;
    }
    let card = |token: Option<&str>| Card {
        id: Id::new(1),
        user_id: Id::new(2),
        token: token.map(str::to_owned),
    };
    let open = Open {
        id: Id::new(1),
        token: Some(SECRET.to_owned()),
    };
    assert_eq!(
        format!("{:?}", card(Some("x"))),
        "Card { id: Id(1), user_id: Id(2), token: Some(\"x\") }"
    );
    loco_orm::exec::set_bind_mask(Some(Arc::new(|name| name == "token")));
    assert_eq!(
        format!("{:?}", card(Some(SECRET))),
        "Card { id: Id(1), user_id: Id(2), token: [FILTERED] }"
    );
    hidden("inspect", &card(Some(SECRET)).inspect());
    assert!(format!("{:?}", card(None)).contains("token: None"));
    assert!(format!("{open:?}").contains(SECRET));
}

/// What the log has of `write`, or the error it ends with, for `token` hidden and `name` not.
async fn told<T: std::fmt::Debug>(
    db: &Db,
    what: &str,
    log: &Log,
    write: impl IntoFuture<Output = Result<T>>,
) -> String {
    let before = log.all().len();
    let ended = write.await;
    let lines = log.all()[before..].join("\n");
    assert!(!lines.is_empty(), "{what}");
    hidden(what, &lines);
    if let Err(error) = ended {
        hidden(what, &error);
        assert!(!error.to_string().contains(SECRET), "{what}: {error}");
        return error.to_string();
    } else {
        assert!(
            lines.contains("[FILTERED]"),
            "{:?}, {what}: {lines}",
            db.dialect()
        );
    }
    lines
}

/// One value in a hidden column and in another, in each kind of statement: neither the log nor an error has it
/// where it is the hidden column's.
#[tokio::test]
async fn a_hidden_value_is_not_told_of_a_write_or_a_condition() {
    if !alone("OWN_SHOWN_WRITES", "1") {
        return;
    }
    loco_orm::exec::set_bind_mask(Some(Arc::new(|name| name == "token")));
    for db in tables("own_qb_told").await {
        run(
            &db,
            "CREATE UNIQUE INDEX own_told_token ON own_shown_users (token)",
        )
        .await;
        let log = Log::default();
        let to = log.clone();
        db.on_statement(move |event| to.push(event.loggable_binds()));
        let new =
            |name: &str, token: &str| Free::new().set(Free::name, name).set(Free::token, token);
        let ann = new("Ann", SECRET).create().on(&db).await.unwrap();
        let bob = new("Bob", "b").create().on(&db).await.unwrap();

        let set = bob
            .clone()
            .change()
            .set(Free::name, "Bobby")
            .set(Free::token, "s3cret1");
        let lines = told(&db, "update", &log, set.update().on(&db)).await;
        assert!(lines.contains("Bobby"), "{lines}");
        let rows = [new("Cid", "s3cret2"), new("Dan", "s3cret3")];
        let lines = told(
            &db,
            "insert_all",
            &log,
            Free::query().insert_all(rows).run().on(&db),
        )
        .await;
        assert!(lines.contains("Cid") && lines.contains("Dan"), "{lines}");
        let both = Free::filter(Free::name.eq("Ann")).filter(Free::token.eq(SECRET));
        let lines = told(&db, "where", &log, both.all().on(&db)).await;
        assert!(lines.contains("Ann"), "{lines}");

        // The same bind for both columns, in either order.
        let mark = if db.dialect() == Dialect::Postgres {
            "$1"
        } else {
            "?1"
        };
        for sql in [
            format!("UPDATE own_shown_users SET name = {mark}, token = {mark} WHERE id = -1"),
            format!("UPDATE own_shown_users SET token = {mark}, name = {mark} WHERE id = -1"),
            format!(
                "DELETE FROM own_shown_users WHERE name = {mark} AND token = {mark} AND id = -1"
            ),
            format!(
                "DELETE FROM own_shown_users WHERE token = {mark} AND name = {mark} AND id = -1"
            ),
            format!("INSERT INTO own_shown_users (name, token) VALUES ('x', {mark})"),
        ] {
            let write = raw::execute(&sql).bind("s3cret4".to_owned());
            told(&db, &sql, &log, write.run().on(&db)).await;
        }

        // PostgreSQL's errors name the row or the value.
        if db.dialect() == Dialect::Postgres {
            let taken = bob.change().set(Free::token, SECRET);
            told(&db, "update, taken", &log, taken.update().on(&db)).await;
            let taken = Free::query().insert_all([new("Eve", SECRET)]);
            told(&db, "insert_all, taken", &log, taken.run().on(&db)).await;
            let number = "CAST($1 AS bigint)";
            for sql in [
                format!("SELECT 1 FROM own_shown_users WHERE token = $1 AND id = {number}"),
                format!("UPDATE own_shown_users SET name = $1, token = $1 WHERE id = {number}"),
                format!("INSERT INTO own_shown_users (name, token, id) VALUES ('x', $1, {number})"),
            ] {
                let wrong = raw::execute(&sql).bind(SECRET.to_owned());
                let error = told(&db, &sql, &log, wrong.run().on(&db)).await;
                assert!(error.contains("[FILTERED]"), "{sql}: {error}");
            }
        }
        drop(ann);
        db.close().await;
    }
}

/// A refused value is not shown, whatever is filtered: an error does not know its model.
#[tokio::test]
async fn no_debug_of_an_error_shows_the_refused_value() {
    for db in tables("own_qb_refused").await {
        let long = format!("{SECRET}{SECRET}");
        let refused = User::new()
            .set(User::name, "Ann")
            .set(User::token, long.as_str());
        let refused = refused.create().on(&db).await.unwrap_err();
        hidden("an error", &refused);
        let Error::Validation(errors) = &refused else {
            panic!("{refused:?}")
        };
        hidden("validation errors", errors);
        hidden("a validation error", &errors.objects().collect::<Vec<_>>());
        assert!(format!("{errors:?}").contains("token"));
        db.close().await;
    }
}

#[test]
fn no_debug_shows_a_key_or_a_password() {
    let key = Key::new(SECRET.as_bytes().to_vec());
    let bytes = format!("{:?}", SECRET.as_bytes());
    for shown in [
        format!("{key:?}"),
        format!("{:?}", StaticKeyProvider::new(vec![key])),
    ] {
        assert!(!shown.contains(&bytes), "{shown}");
    }
    let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": [SECRET, SECRET], "deterministic_key": SECRET, "key_derivation_salt": SECRET
    }))
    .unwrap();
    hidden("the encryption settings", &config);

    let url = format!("postgres://ann:{SECRET}@db/app?sslpassword={SECRET}&application_name=x");
    let query = format!("postgres://db/app?user=ann&password={SECRET}");
    for url in [&url, &query] {
        hidden(
            "connection options",
            &loco_orm::ConnectOptions::new(url.as_str()),
        );
        hidden("a task's database", &DbConfig::from_url("primary", url));
        let parsed = DatabaseUrl::parse(url).unwrap();
        hidden("a parsed URL", &parsed);
        let configs = DatabaseConfigs::new().env("production", parsed);
        hidden("the configurations", &configs);
        let options = DbConsoleOptions {
            include_password: true,
            ..DbConsoleOptions::default()
        };
        let config = &configs.configs_for(ConfigsFor::default())[0];
        let console = config.dbconsole(&options).unwrap();
        assert_eq!(console.env("PGPASSWORD"), Some(SECRET));
        hidden("the console command", &console);
    }
    let env = vec![("PGPASSWORD".to_owned(), SECRET.to_owned())];
    let dump = StructureDump {
        env: env.clone(),
        ..StructureDump::default()
    };
    hidden("a structure dump", &dump);
    let load = StructureLoad {
        env,
        ..StructureLoad::default()
    };
    hidden("a structure load", &load);
}

/// Rails' `inspect` and `validate!` of a configuration: its adapter's class and none of its settings.
#[test]
fn a_configuration_is_inspected_and_validated_by_its_adapter() {
    let adapters = AdapterRegistry::default();
    let config = |url: &str| {
        let configs = DatabaseConfigs::new()
            .named_url("test", "primary", url)
            .unwrap();
        configs.configurations().remove(0)
    };
    let known = config("postgres://me:s3cret@h/app");
    known.validate(&adapters).unwrap();
    assert_eq!(
        known.inspect(&adapters).unwrap(),
        "#<EnvConfig env_name=test name=primary adapter_class=PostgreSQLAdapter>"
    );
    let unknown = config("ibm-db://me:s3cret@h/app");
    assert_eq!(unknown.adapter(), Some("ibm_db"));
    let refused = unknown.validate(&adapters).unwrap_err().to_string();
    assert!(
        refused.contains("nonexistent 'ibm_db' adapter"),
        "{refused}"
    );
    assert!(unknown.inspect(&adapters).is_err());
}

/// The parts of an entry's `url:` win over its other keys, which stay; a URL is resolved as it is.
#[test]
fn a_url_beside_other_keys_is_laid_over_them() {
    let entry = DatabaseUrl::parse("postgres://base/app?max_connections=3").unwrap();
    let configs = DatabaseConfigs::new()
        .env_url_over("test", "postgres://other", entry)
        .unwrap();
    let found = configs
        .resolve("test", Some("postgres://unused/unused"))
        .unwrap();
    assert_eq!(found.host.as_deref(), Some("other"));
    assert_eq!(found.database.as_deref(), Some("app"));
    assert_eq!(found.param("max_connections"), Some("3"));
    let given = configs
        .resolve("sqlite3:own.db", Some("postgres://unused/unused"))
        .unwrap();
    assert_eq!(
        (given.dialect, given.database.as_deref()),
        (Some(Dialect::Sqlite), Some("own.db"))
    );
}
