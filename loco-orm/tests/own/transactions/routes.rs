//! Which database a base, a role and a shard lead to, and what is refused there.
use loco_orm::prelude::*;
use std::time::Duration;

use loco_orm::{
    raw, Base, ConnectOptions, DatabaseSelector, Db, Error, MessageVerifiers, Registry, Resolver,
    Role, Scope, SelectorContext, Session, ShardKey,
};

use super::{dbs, run};

const ONE: ShardKey = ShardKey("one");
const TWO: ShardKey = ShardKey("two");

async fn memory() -> Db {
    Db::connect("sqlite::memory:").await.unwrap()
}

/// A shard with a writing role only refuses the reading one; the others keep both.
#[tokio::test]
async fn a_writing_only_shard_has_no_reading_role() {
    let base = Base::ROOT;
    let (first, second) = (memory().await, memory().await);
    let ids = (first.pool_id(Role::Writing), second.pool_id(Role::Writing));
    let registry = Registry::new()
        .connect(base, ONE, first)
        .connect_writing_only(base, TWO, second);
    let route = |shard, role| registry.route(base, &Scope::new().shard(shard).role(role));

    assert_eq!(route(ONE, Role::Writing).unwrap().pool_id(), ids.0);
    assert_eq!(route(ONE, Role::Reading).unwrap().shard(), ONE);
    assert_eq!(route(TWO, Role::Writing).unwrap().pool_id(), ids.1);
    let refused = route(TWO, Role::Reading).err().unwrap();
    assert!(
        matches!(&refused, Error::ConnectionNotDefined { shard, role, .. } if shard == "two" && role == "reading"),
        "{refused}"
    );
    assert_eq!(registry.default_shard(base), ONE);
    assert_eq!(registry.shards(base), [ONE, TWO]);
}

#[model(table_name = "own_members")]
#[has_secure_password(algorithm = argon2id, cost = 4)]
pub struct Member {
    pub id: Id<Member>,
    pub email: String,
}

/// `password` as bcrypt, as Rails stores it (cost 4).
const BCRYPT: &str = "$2b$04$IfYdFfWEb65Hy0j8V22lUO.rNPxoDWwbQvXCE1Lz7Ordib97iKxAC";

/// Signing in replaces a bcrypt digest with an argon2id one, unless writes are prevented: then the
/// person still signs in and the row stays.
#[tokio::test]
async fn sign_in_replaces_an_old_digest_only_where_writes_are_allowed() {
    MessageVerifiers::new("secret").unwrap().install();
    for db in dbs("own_tx_digest").await {
        run(
            &db,
            "CREATE TABLE own_members (id INTEGER PRIMARY KEY, email TEXT NOT NULL, password_digest TEXT NOT NULL)",
        )
        .await;
        run(
            &db,
            &format!("INSERT INTO own_members VALUES (1, 'a', '{BCRYPT}')"),
        )
        .await;
        let registry = Registry::new().connect(Base::ROOT, ShardKey::DEFAULT, db.clone());
        for (prevent, kept) in [(true, true), (false, false)] {
            let scope = Scope::new().preventing_writes(prevent);
            let routed = registry.route(Base::ROOT, &scope).unwrap();
            let found = Member::authenticate_by(Member::email.eq("a"), "password")
                .on(&routed)
                .await
                .unwrap();
            assert!(found.is_some(), "preventing: {prevent}");
            let sql = "SELECT password_digest FROM own_members";
            let (digest,) = raw::query::<(String,)>(sql).one().on(&db).await.unwrap();
            assert_eq!(digest == BCRYPT, kept, "preventing: {prevent}");
        }
        db.close().await;
    }
}

/// Rails: "There can only be one `primary_abstract_class` in an application."
#[test]
fn there_is_one_primary_abstract_class() {
    let (first, second) = (Base("PrimaryBase"), Base("OtherBase"));
    let registry = Registry::new().primary_abstract_class(first).unwrap();
    assert!(registry.application_record_class(first));
    assert!(!registry.application_record_class(Base::APPLICATION_RECORD));
    assert!(registry.primary_class(first) && registry.primary_class(Base::ROOT));
    assert!(!registry.primary_class(second));
    assert!(registry.abstract_class(first) && !registry.abstract_class(Base::ROOT));

    let registry = registry.primary_abstract_class(first).unwrap();
    let refused = registry.primary_abstract_class(second).err().unwrap();
    assert!(
        matches!(&refused, Error::Configuration(why) if why.contains("PrimaryBase")),
        "{refused}"
    );
}

/// The pools a role has, and the shards a base has.
#[tokio::test]
async fn a_registry_lists_its_pools_and_shards() {
    let other = Base("AnimalsBase");
    let (one, two) = (memory().await, memory().await);
    let split =
        Db::connect_with(ConnectOptions::new("sqlite::memory:").replica_url("sqlite::memory:"))
            .await
            .unwrap();
    let id = |db: &Db, role| db.pool_id(role);
    let (one_id, two_id) = (id(&one, Role::Writing), id(&two, Role::Writing));
    let (split_id, replica_id) = (id(&split, Role::Writing), id(&split, Role::Reading));
    assert_eq!(id(&one, Role::Reading), one_id, "one pool, both roles");
    assert_ne!(split_id, replica_id, "the replica is a pool of its own");

    let registry = Registry::new()
        .connect(Base::ROOT, ONE, one)
        .connect(Base::ROOT, TWO, split.clone())
        .connect(other, ShardKey::DEFAULT, two);
    assert_eq!(registry.shards(Base::ROOT), [ONE, TWO]);
    assert_eq!(registry.shards(other), [ShardKey::DEFAULT]);
    assert_eq!(registry.shard_keys(other), []);
    let mut writing = registry.pool_ids(Some(Role::Writing));
    writing.sort_unstable();
    let mut wanted = [one_id, two_id, split_id];
    wanted.sort_unstable();
    assert_eq!(writing, wanted);
    assert_eq!(registry.pool_ids(Some(Role::Reading)), [replica_id]);
    assert_eq!(registry.pool_ids(None).len(), 4);

    let registry = Registry::new().connect_writing_only(Base::ROOT, ONE, split);
    assert_eq!(registry.pool_ids(None), [split_id], "no reading role");
}

/// A named role leads to the database registered for it.
#[tokio::test]
async fn a_named_role_has_a_database_of_its_own() {
    let (main, second) = (memory().await, memory().await);
    let (main_id, second_id) = (main.pool_id(Role::Writing), second.pool_id(Role::Writing));
    let registry = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, main)
        .connect_named(Base::ROOT, ShardKey::DEFAULT, "secondary", second);
    let route = |role| registry.route(Base::ROOT, &Scope::new().role(role));
    assert_eq!(route(Role::Writing).unwrap().pool_id(), main_id);
    assert_eq!(
        route(Role::Named("secondary")).unwrap().pool_id(),
        second_id
    );
    let refused = route(Role::Named("third")).err().unwrap();
    assert!(
        matches!(&refused, Error::ConnectionNotDefined { role, .. } if role == "third"),
        "{refused}"
    );
}

/// What a scope lets write: the writing role, unless it prevents writes. Naming bases changes
/// only those.
#[tokio::test]
async fn a_scope_refuses_writes_by_role_and_by_request() {
    let other = Base("AnimalsBase");
    for db in dbs("own_tx_scope").await {
        let registry = Registry::new()
            .connect(Base::ROOT, ShardKey::DEFAULT, db.clone())
            .connect(other, ShardKey::DEFAULT, db.clone());
        let bases = [other];
        let on = Scope::new();
        let on = on.on(&bases);
        for (scope, base, refused) in [
            (Scope::new(), Base::ROOT, false),
            (Scope::new().role(Role::Reading), Base::ROOT, true),
            (Scope::new().preventing_writes(true), Base::ROOT, true),
            (on.role_preventing(Role::Writing, true), other, true),
            (on.role_preventing(Role::Writing, true), Base::ROOT, false),
            (on.role_preventing(Role::Writing, false), other, false),
            (on.role(Role::Reading), other, true),
        ] {
            let routed = registry.route(base, &scope).unwrap();
            assert_eq!(routed.is_preventing_writes(), refused, "{scope:?}");
            let sql = "INSERT INTO rows_of (title) VALUES ('x')";
            let out = raw::execute(sql).run().on(&routed).await;
            assert_eq!(
                matches!(out, Err(Error::ReadOnly { .. })),
                refused,
                "{scope:?}: {out:?}"
            );
            assert_eq!(out.is_ok(), !refused, "{scope:?}: {out:?}");
        }
        db.close().await;
    }
}

/// Reads go to the replica unless the session wrote a moment ago; writes never do.
#[test]
fn a_session_reads_its_own_writes() {
    let at = |s: i64| Timestamp::from_timestamp(s, 0).unwrap();
    let delay = Duration::from_secs(2);
    let quiet = DatabaseSelector::new(delay);
    let wrote = quiet.after_write(at(100));
    for (selector, now, read, role) in [
        (&quiet, 100, true, Role::Reading),
        (&quiet, 100, false, Role::Writing),
        (&wrote, 101, true, Role::Writing),
        (&wrote, 102, true, Role::Reading),
        (&wrote, 500, false, Role::Writing),
    ] {
        assert_eq!(selector.role(at(now), read), role, "{now} {read}");
    }
    let mut session = Session::new(None::<i64>);
    assert_eq!(session.last_write(), at(0));
    session.update_last_write(at(100));
    assert_eq!(session.last_write(), at(100));
}

#[test]
fn an_integer_shard_key_keeps_its_number() {
    assert_eq!(ShardKey::int(42).as_int(), Some(42));
    assert_eq!(ONE.as_int(), None);
}

#[test]
fn shard_swapping_is_prohibited_for_the_bases_named() {
    let (own, other) = (Base("Own"), Base("Other"));
    let plain = Scope::new().role(Role::Reading).shard(ONE);
    assert!(!plain.shard_swapping_prohibited(own));
    let one = plain.on(&[own]).prohibit_shard_swapping();
    assert!(one.shard_swapping_prohibited(own));
    assert!(!one.shard_swapping_prohibited(other));
    let every = plain.on(&[own, other]).prohibit_shard_swapping();
    assert!(every.shard_swapping_prohibited(own) && every.shard_swapping_prohibited(other));
}

/// Rails: an abstract class has no table, so no columns either.
#[tokio::test]
async fn an_abstract_class_has_no_table() {
    let db = memory().await;
    let base = Base::APPLICATION_RECORD;
    assert_eq!(base.table_name(), None);
    let refused = base.columns_hash(&db).await.unwrap_err();
    assert!(
        matches!(refused, Error::TableNotSpecified { .. }),
        "{refused}"
    );
    assert!(base.attribute_names(&db).await.is_empty());
}

#[tokio::test]
async fn a_route_is_named_by_base_shard_and_role() {
    let registry = Registry::new().connect(Base::ROOT, ONE, memory().await);
    let scope = Scope::new().shard(ONE).role(Role::Reading);
    let routed = registry.route(Base::ROOT, &scope).unwrap();
    assert_eq!(routed.label(), "ActiveRecord::Base:one:reading");
}

/// A base is connected once a pool of it holds a connection, and sharded once it has a named shard.
#[tokio::test]
async fn a_registry_knows_what_is_connected() {
    let db = memory().await;
    let registry = Registry::new().connect(Base::ROOT, ONE, db.clone());
    run(&db, "SELECT 1").await;
    assert!(registry.connected(Base::ROOT, ONE));
    assert!(!registry.connected(Base::ROOT, TWO), "no such shard");
    assert!(registry.sharded(Base::ROOT));
    db.close().await;
    assert!(!registry.connected(Base::ROOT, ONE), "the pool is closed");

    let registry = Registry::new().connect(Base::ROOT, ShardKey::DEFAULT, memory().await);
    assert!(!registry.sharded(Base::ROOT));
}

/// A session that travels with the response.
struct Cookie(Timestamp);

impl SelectorContext for Cookie {
    fn last_write(&self) -> Timestamp {
        self.0
    }
    fn update_last_write(&mut self, now: Timestamp) {
        self.0 = now;
    }
    fn save(&mut self, response: &mut serde_json::Map<String, serde_json::Value>) {
        response.insert("last_write".into(), self.0.timestamp().into());
    }
}

#[tokio::test]
async fn the_response_learns_of_the_last_write() {
    let at = |s: i64| Timestamp::from_timestamp(s, 0).unwrap();
    let mut resolver = Resolver::new(Cookie(at(0)));
    resolver.write(at(100), |_scope| async {}).await;
    let mut response = serde_json::Map::new();
    resolver.update_context(&mut response);
    assert_eq!(response["last_write"], 100);
}

#[tokio::test]
async fn a_replica_pool_has_counters_of_its_own() {
    let options = ConnectOptions::new("sqlite::memory:");
    let split = Db::connect_with(options.replica_url("sqlite::memory:"));
    let split = split.await.unwrap();
    assert!(split.replica_pool_status().is_some());
    assert!(memory().await.replica_pool_status().is_none());
}

#[model(table_name = "own_pictures", database = "Pictures")]
pub struct Picture {
    pub id: Id<Picture>,
    pub name: String,
}

#[model(table_name = "own_remarks")]
pub struct Remark {
    pub id: Id<Remark>,
    #[polymorphic(Picture)]
    pub about: Option<RemarkAbout>,
}

/// The target of a polymorphic association is read from the database of its own model.
#[tokio::test]
async fn a_polymorphic_target_is_read_from_its_own_database() {
    let (here, there) = (memory().await, memory().await);
    for (db, name) in [(&here, "wrong"), (&there, "right")] {
        run(
            db,
            "CREATE TABLE own_pictures (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        )
        .await;
        run(
            db,
            &format!("INSERT INTO own_pictures VALUES (1, '{name}')"),
        )
        .await;
    }
    run(
        &here,
        "CREATE TABLE own_remarks (id INTEGER PRIMARY KEY, about_type TEXT, about_id INTEGER)",
    )
    .await;
    run(&here, "INSERT INTO own_remarks VALUES (1, 'Picture', 1)").await;
    let registry = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, here.clone())
        .connect(Base("Pictures"), ShardKey::DEFAULT, there);
    let routed = here.routed_by(registry);
    let read = Remark::query().includes(Remark::about).all().on(&routed);
    let shown = format!("{:?}", read.await.unwrap());
    assert!(
        shown.contains("right") && !shown.contains("wrong"),
        "{shown}"
    );
}

/// Rails: "calling `connected_to` is only allowed on the abstract class that established the connection."
#[tokio::test]
async fn a_swap_for_one_base_needs_a_connection_of_its_own() {
    let (own, named, other) = (Base("Own"), Base("Named"), Base("Other"));
    let registry = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, memory().await)
        .connect(own, ShardKey::DEFAULT, memory().await)
        .connect_named(named, ShardKey::DEFAULT, "jobs", memory().await);
    let plain = Scope::new();
    let reading = |bases: &[Base]| plain.on(bases).role(Role::Reading);
    assert!(registry.route(own, &reading(&[own])).is_ok());
    let jobs = plain.on(&[named]).role(Role::Named("jobs"));
    assert!(registry.route(named, &jobs).is_ok());
    let refused = registry.route(other, &reading(&[other])).err().unwrap();
    assert!(
        matches!(&refused, Error::Configuration(why) if why.contains("abstract class")),
        "{refused}"
    );
    // Of several bases, or when nothing is swapped, only the connection is missing.
    let kept = plain.on(&[other]).prohibit_shard_swapping();
    for scope in [reading(&[other, own]), kept] {
        let missing = registry.route(other, &scope).err().unwrap();
        assert!(
            matches!(&missing, Error::ConnectionNotDefined { connection_name, .. } if connection_name == "Other"),
            "{missing}"
        );
    }
}

#[tokio::test]
async fn a_scope_swaps_or_holds_every_base() {
    let registry = Registry::new()
        .connect(Base::ROOT, ONE, memory().await)
        .connect(Base::ROOT, TWO, memory().await);
    let scope = Scope::new().connected_to(Role::Reading, TWO);
    let routed = registry.route(Base::ROOT, &scope).unwrap();
    assert_eq!((routed.role(), routed.shard()), (Role::Reading, TWO));
    let held = Scope::new().prohibit_shard_swapping();
    assert!(held.shard_swapping_prohibited(Base::ROOT));
    let refused = registry.route(Base::ROOT, &held.shard(TWO)).err().unwrap();
    assert!(
        matches!(&refused, Error::Configuration(why) if why.contains("prohibited")),
        "{refused}"
    );
}

/// Rails `reading_request?`.
#[test]
fn get_and_head_only_read() {
    for (method, reads) in [
        ("GET", true),
        ("HEAD", true),
        ("POST", false),
        ("get", false),
    ] {
        assert_eq!(
            DatabaseSelector::is_reading_method(method),
            reads,
            "{method}"
        );
    }
}
