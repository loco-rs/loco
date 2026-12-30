//! Scopes and selectors: which role and shard they lead to. And a routed handle used as a database.
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{
    exec::Deferred, raw, Base, ConnectOptions, Current, DatabaseSelector, Db,
    DeprecatedAssociations, DeprecationMode, Error, Executor, FixedClock, Registry, Resolver, Role,
    RoleConfig, Scope, SelectorContext, Session, ShardKey, ShardSelector, TxOptions,
};

use super::blocks::{carts, Cart};
use super::handles::Entry;
use super::{count, dbs, run, statements, targets, Log};

const ONE: ShardKey = ShardKey("one");
const TWO: ShardKey = ShardKey("two");
const ADD: &str = "INSERT INTO rows_of (title) VALUES ('x')";

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_timestamp(seconds, 0).unwrap()
}

async fn memory() -> Db {
    Db::connect("sqlite::memory:").await.unwrap()
}

/// A registry of `db` alone, and the way to its writing role.
fn alone_at(db: &Db) -> (Registry, loco_orm::Routed) {
    let registry = Registry::new().connect(Base::ROOT, ShardKey::DEFAULT, db.clone());
    let routed = registry.route(Base::ROOT, &Scope::new()).unwrap();
    (registry, routed)
}

/// Rails `!connection.active_record`: every pool that is established is announced, once.
#[tokio::test]
async fn a_new_pool_is_announced() {
    let log = Log::default();
    let heard = log.clone();
    let registry = Registry::new()
        .on_connect(move |event| {
            heard.push(format!(
                "{:?} {} {} {}",
                event.config, event.connection_name, event.role, event.shard.0
            ));
        })
        .connect(Base::ROOT, ONE, memory().await)
        .connect(Base("Animals"), TWO, memory().await);
    assert_eq!(
        log.all(),
        [
            "Sqlite ActiveRecord::Base writing one",
            "Sqlite Animals writing two"
        ]
    );
    assert_eq!(registry.pools().len(), 2);
}

/// A writing-only pool and one of a named role are announced like any other.
#[tokio::test]
async fn a_pool_of_one_role_is_announced() {
    let log = Log::default();
    let heard = log.clone();
    let registry = Registry::new()
        .on_connect(move |event| {
            heard.push(format!(
                "{} {} {}",
                event.connection_name, event.role, event.shard.0
            ));
        })
        .connect_writing_only(Base::ROOT, ONE, memory().await)
        .connect_named(Base("Animals"), TWO, "secondary", memory().await);
    assert_eq!(
        log.all(),
        ["ActiveRecord::Base writing one", "Animals secondary two"]
    );
    drop(registry);
}

/// The class that shares the pool of the root answers the configuration it was given.
#[tokio::test]
async fn the_primary_class_answers_its_configuration() {
    let config = RoleConfig {
        name: "primary".to_owned(),
        database: Some("app".to_owned()),
    };
    for base in [Base::APPLICATION_RECORD, Base::ROOT, Base("Animals")] {
        let registry = Registry::new()
            .connect(base, ShardKey::DEFAULT, memory().await)
            .with_config(base, ShardKey::DEFAULT, Role::Writing, config.clone());
        let routed = registry.route(base, &Scope::new()).unwrap();
        assert_eq!(
            routed.db_config(&registry),
            Some(config.clone()),
            "{base:?}"
        );
    }
}

/// Rails `retrieve_connection_pool` and `remove_connection_pool`.
#[tokio::test]
async fn a_pool_can_be_looked_up_and_removed() {
    let (one, two) = (memory().await, memory().await);
    let ids = [one.pool_id(Role::Writing), two.pool_id(Role::Writing)];
    let registry = Registry::new()
        .connect(Base::ROOT, ONE, one)
        .connect(Base::ROOT, TWO, two);
    let id = |registry: &Registry, shard| {
        let pool = registry.retrieve_connection_pool(Base::ROOT, shard);
        pool.map(|db| db.pool_id(Role::Writing))
    };
    assert_eq!(id(&registry, ONE), Some(ids[0]));
    assert_eq!(id(&registry, TWO), Some(ids[1]));
    assert_eq!(id(&registry, ShardKey::DEFAULT), None);
    let registry = registry.remove_connection_pool(Base::ROOT, ONE);
    assert_eq!(id(&registry, ONE), None);
    assert_eq!(id(&registry, TWO), Some(ids[1]));
}

/// Rails `ActiveRecord.writing_role = :main`: the renamed roles write and read as the usual ones do.
#[tokio::test]
async fn the_two_roles_can_be_renamed() {
    let (main, spare) = (Role::Named("main"), Role::Named("spare"));
    let db = memory().await;
    let registry =
        Registry::new()
            .with_default_roles(main, spare)
            .connect(Base::ROOT, ShardKey::DEFAULT, db);
    assert_eq!(registry.writing_role(), main);
    assert_eq!(registry.reading_role(), spare);
    let route = |scope: &Scope| registry.route(Base::ROOT, scope).unwrap();
    assert_eq!(route(&Scope::new()).role(), main);
    assert!(!route(&Scope::new()).is_preventing_writes());
    assert!(route(&Scope::new().role(spare)).is_preventing_writes());
}

/// Rails `setup_shared_connection_pool` (tests share the writing pool with every role): a role on a
/// shard that has no writing pool is a mistake in the configuration.
#[tokio::test]
async fn every_role_needs_a_writing_pool_to_share() {
    let secondary = "secondary";
    let full = Registry::new()
        .connect(Base::ROOT, ONE, memory().await)
        .connect_named(Base::ROOT, ONE, secondary, memory().await);
    full.setup_shared_connection_pool().unwrap();
    let missing = full.connect_named(Base::ROOT, TWO, secondary, memory().await);
    let refused = missing.setup_shared_connection_pool().unwrap_err();
    assert!(matches!(refused, Error::Configuration(_)), "{refused}");
    let said = refused.to_string();
    assert!(
        said.contains(":secondary") && said.contains(":two"),
        "{said}"
    );

    // With the writing role renamed, its pool is the one registered under that name.
    let renamed = Registry::new()
        .with_default_roles(Role::Named("main"), Role::Reading)
        .connect_named(Base::ROOT, ONE, "main", memory().await)
        .connect_named(Base::ROOT, ONE, secondary, memory().await);
    renamed.setup_shared_connection_pool().unwrap();
    let missing = Registry::new()
        .with_default_roles(Role::Named("main"), Role::Reading)
        .connect(Base::ROOT, ONE, memory().await)
        .connect_named(Base::ROOT, ONE, secondary, memory().await);
    assert!(missing.setup_shared_connection_pool().is_err());
}

/// Rails `default_shard`: the first one registered, unless another is named.
#[tokio::test]
async fn the_default_shard_can_be_named() {
    let registry = Registry::new()
        .connect(Base::ROOT, ONE, memory().await)
        .connect(Base::ROOT, TWO, memory().await);
    let shard = |registry: &Registry| {
        let routed = registry.route(Base::ROOT, &Scope::new()).unwrap();
        routed.shard()
    };
    assert_eq!(shard(&registry), ONE);
    let registry = registry.with_default_shard(Base::ROOT, TWO);
    assert_eq!(shard(&registry), TWO);
}

/// Rails `connection_db_config`.
#[tokio::test]
async fn a_route_knows_the_configuration_of_its_role() {
    let config = |name: &str| RoleConfig {
        name: name.to_owned(),
        database: Some(format!("{name}.db")),
    };
    let registry = Registry::new()
        .connect(Base::ROOT, ONE, memory().await)
        .with_config(Base::ROOT, ONE, Role::Writing, config("primary"))
        .with_config(Base::ROOT, ONE, Role::Reading, config("replica"));
    for (role, wanted) in [(Role::Writing, "primary"), (Role::Reading, "replica")] {
        let routed = registry
            .route(Base::ROOT, &Scope::new().role(role))
            .unwrap();
        assert_eq!(routed.db_config(&registry), Some(config(wanted)));
    }
}

/// Rails `clear_all_connections!`: the idle connections of every pool are closed.
#[tokio::test]
async fn every_pool_can_be_disconnected() {
    for db in dbs("own_rt_close").await {
        let registry = Registry::new()
            .connect(Base::ROOT, ONE, db.clone())
            .connect(Base::ROOT, TWO, memory().await)
            .connect(Base("Animals"), ONE, memory().await);
        for pool in registry.pools() {
            run(pool, "SELECT 1").await;
        }
        assert_eq!(registry.disconnect_all().await, 3);
        assert_eq!(registry.disconnect_all().await, 0);
        assert_eq!(db.pool_status().size, 0);
        db.close().await;
    }
}

/// Rails `connected_to_all_shards`: every named shard, each with what the scope asked for.
#[tokio::test]
async fn a_scope_can_reach_every_shard() {
    let registry = Registry::new()
        .connect(Base::ROOT, ONE, memory().await)
        .connect(Base::ROOT, TWO, memory().await);
    let reading = Scope::new().role(Role::Reading);
    let all = registry.route_all_shards(Base::ROOT, &reading).unwrap();
    let labels: Vec<_> = all.iter().map(loco_orm::Routed::label).collect();
    assert_eq!(
        labels,
        [
            "ActiveRecord::Base:one:reading",
            "ActiveRecord::Base:two:reading"
        ]
    );
}

/// Rails `connected_to(role:, shard:)`, for the bases named.
#[tokio::test]
async fn a_scope_can_set_role_and_shard_together() {
    let other = Base("Animals");
    let registry = Registry::new()
        .connect(Base::ROOT, ONE, memory().await)
        .connect(other, ONE, memory().await)
        .connect(other, TWO, memory().await);
    let scope = Scope::new().on(&[other]).connected_to(Role::Reading, TWO);
    let label = |base| registry.route(base, &scope).unwrap().label();
    assert_eq!(label(other), "Animals:two:reading");
    assert_eq!(label(Base::ROOT), "ActiveRecord::Base:one:writing");
}

/// Rails `ShardSelector`: the request runs on the shard the resolver names, and cannot leave it
/// unless the lock is off.
#[tokio::test]
async fn a_request_stays_on_the_shard_chosen_for_it() {
    let registry = Registry::new()
        .connect(Base::ROOT, ONE, memory().await)
        .connect(Base::ROOT, TWO, memory().await);
    let route = |scope: &Scope| registry.route(Base::ROOT, scope);
    for lock in [true, false] {
        let selector = ShardSelector::new(|| TWO).lock(lock);
        selector.call(|scope| {
            assert_eq!(route(scope).unwrap().shard(), TWO);
            let left = route(&scope.shard(ONE));
            assert_eq!(left.is_err(), lock);
            assert_eq!(scope.shard_swapping_prohibited(Base::ROOT), lock);
        });
        assert_eq!(route(&selector.scope()).unwrap().shard(), TWO);
    }
    let locked = ShardSelector::new(|| TWO);
    assert!(
        route(&locked.scope().shard(ONE)).is_err(),
        "locked unless told otherwise"
    );
}

/// Rails `DatabaseSelector`: a read is kept from writing, whichever database it goes to.
#[tokio::test]
async fn a_selector_sends_reads_away_and_keeps_them_from_writing() {
    let (registry, _) = alone_at(&memory().await);
    let selector = DatabaseSelector::new(Duration::from_secs(2));
    assert_eq!(selector.last_write(), None);
    let wrote = selector.after_write(at(100));
    assert_eq!(wrote.last_write(), Some(at(100)));
    for (now, read, role, prevented) in [
        (101, true, Role::Writing, true),
        (110, true, Role::Reading, true),
        (110, false, Role::Writing, false),
    ] {
        let scope = wrote.scope(at(now), read);
        let routed = registry.route(Base::ROOT, &scope).unwrap();
        assert_eq!(routed.role(), role, "{now} {read}");
        assert_eq!(routed.is_preventing_writes(), prevented, "{now} {read}");
    }
}

/// Rails `Resolver#read`: the primary answers for two seconds after a write, unless the delay is another.
#[tokio::test]
async fn a_resolver_reads_from_the_primary_for_a_while_after_a_write() {
    let (registry, _) = alone_at(&memory().await);
    let mut session = Session::new(None::<i64>);
    session.update_last_write(at(100));
    for (delay, now, role) in [
        (None, 101, Role::Writing),
        (None, 102, Role::Reading),
        (None, 103, Role::Reading),
        (Some(10), 109, Role::Writing),
        (Some(10), 110, Role::Reading),
    ] {
        let mut resolver = Resolver::new(session.clone());
        if let Some(seconds) = delay {
            resolver = resolver.delay(Duration::from_secs(seconds));
        }
        let scope = resolver.read(at(now));
        let routed = registry.route(Base::ROOT, &scope).unwrap();
        assert_eq!(routed.role(), role, "{delay:?} {now}");
        assert!(routed.is_preventing_writes(), "a read never writes");
    }
}

/// A transaction on a route runs on its database: the replica for a reading role, and nothing is
/// written where the scope prevents it.
#[tokio::test]
async fn a_routed_transaction_runs_on_the_database_of_its_role() {
    for db in dbs("own_rt_tx").await {
        let (registry, routed) = alone_at(&db);
        let add = async |on: &loco_orm::Routed, fail: bool| {
            on.transaction::<_, _, Error>(async |tx| {
                raw::execute(ADD).run().on(tx).await?;
                if fail {
                    return Err(Error::Configuration("stop".to_owned()));
                }
                Ok(())
            })
            .await
        };
        add(&routed, false).await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 1);
        assert!(add(&routed, true).await.is_err());
        assert_eq!(count(&db, "rows_of").await, 1);
        let reading = Scope::new().role(Role::Reading);
        let reading = registry.route(Base::ROOT, &reading).unwrap();
        let refused = add(&reading, false).await.unwrap_err();
        assert!(matches!(refused, Error::ReadOnly { .. }), "{refused}");
        db.close().await;
    }
}

/// The transaction of a reading role reads the replica, the one of a writing role the primary.
#[tokio::test]
async fn a_routed_transaction_reads_where_its_role_reads() {
    let (here, there) = (super::File::new("rt_here"), super::File::new("rt_there"));
    for (file, name) in [(&here, "primary"), (&there, "replica")] {
        let db = Db::connect(&file.url()).await.unwrap();
        run(&db, "CREATE TABLE names (name TEXT)").await;
        run(&db, &format!("INSERT INTO names VALUES ('{name}')")).await;
        db.close().await;
    }
    let options = ConnectOptions::new(here.url()).replica_url(there.url());
    let db = Db::connect_with(options).await.unwrap();
    let (registry, _) = alone_at(&db);
    for (role, wanted) in [(Role::Writing, "primary"), (Role::Reading, "replica")] {
        let routed = registry
            .route(Base::ROOT, &Scope::new().role(role))
            .unwrap();
        let name = routed
            .transaction::<_, _, Error>(async |tx| {
                let names = raw::query::<(String,)>("SELECT name FROM names");
                Ok(names.one().on(tx).await?.0)
            })
            .await
            .unwrap();
        assert_eq!(name, wanted);
    }
    db.close().await;
}

/// A record saved through a route has the time of its database's clock.
#[tokio::test]
async fn a_routed_save_uses_the_clock_of_its_database() {
    for options in targets("own_rt_save").await {
        let options = options.clock(FixedClock(at(500))).max_connections(1);
        let db = Db::connect_with(options).await.unwrap();
        carts(&db).await;
        let (_, routed) = alone_at(&db);
        assert_eq!(routed.now(), at(500));
        assert_eq!(routed.dialect(), db.dialect());
        let cart = Cart::new().create().on(&routed).await.unwrap();
        assert_eq!(cart.updated_at, at(500));
        db.close().await;
    }
}

/// Outside a transaction there is no commit to wait for: a callback runs at once on a route too.
#[tokio::test]
async fn a_routed_handle_is_no_transaction() {
    for db in dbs("own_rt_plain").await {
        let (_, routed) = alone_at(&db);
        let log = Log::default();
        let (kept, undone) = (log.clone(), log.clone());
        let committed = move |_| {
            kept.push("committed");
            Ok(())
        };
        let rolled_back = move |_| {
            undone.push("rolled back");
            Ok(())
        };
        routed
            .__defer(Deferred::new(Op::Update, committed, rolled_back))
            .unwrap();
        assert_eq!(log.all(), ["committed"]);
        assert_eq!(routed.transaction_uuid(), None);
        db.close().await;
    }
}

/// The observers of the database hear what is done through a route.
#[tokio::test]
async fn observers_hear_of_routed_queries() {
    for db in dbs("own_rt_heard").await {
        carts(&db).await;
        let (_, routed) = alone_at(&db);
        let (made, sent) = (Log::default(), statements(&db));
        let to = made.clone();
        db.on_instantiation(move |event| {
            to.push(format!("{} {}", event.model(), event.record_count()))
        });
        Cart::new().create().on(&routed).await.unwrap();
        let read = Cart::query().all().on(&routed).await.unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(made.all().last().map(String::as_str), Some("Cart 1"));
        assert!(sent.count("INSERT") == 1 && sent.count("SELECT") == 1);

        db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Raise));
        let refused = Cart::query().includes(Cart::old_lines).all().on(&routed);
        assert!(refused.await.is_err(), "the use is reported");
        db.close().await;
    }
}

/// Rails `connection.preventing_writes?` of any handle.
fn prevents(on: &impl Executor) -> bool {
    on.is_preventing_writes()
}

/// Rails `connection.preventing_writes?` and `no_touching?`, asked of a route.
#[tokio::test]
async fn a_route_says_what_it_refuses() {
    let (registry, routed) = alone_at(&memory().await);
    assert!(!prevents(&routed));
    assert!(!routed.no_touching_for::<Cart>());
    let scope = Scope::new().preventing_writes(true);
    let quiet = registry.route(Base::ROOT, &scope).unwrap();
    assert!(prevents(&quiet));
}

/// A database connected under `no_touching` stays so on the route that leads to it.
#[tokio::test]
async fn a_route_keeps_the_no_touching_of_its_database() {
    let db = memory().await;
    let quiet = db.no_touching::<Cart>();
    let (_registry, routed) = alone_at(quiet.__pool().unwrap());
    assert!(routed.no_touching_for::<Cart>());
    assert!(!routed.no_touching_for::<Entry>());
    let muted = db.suppress::<Cart>();
    let (_registry, routed) = alone_at(muted.__pool().unwrap());
    let refused = Cart::new().create().on(&routed).await;
    assert!(
        matches!(refused, Err(Error::Suppressed { .. })),
        "{refused:?}"
    );
}

/// Rails `connects_to database: { main: .., spare: .. }` under `writing_role = :main; reading_role = :spare`: each role runs
/// on the database connected under its name.
#[tokio::test]
async fn a_renamed_role_runs_on_the_database_connected_under_its_name() {
    let (main, spare) = (Role::Named("main"), Role::Named("spare"));
    let dbs = [memory().await, memory().await];
    let ids = dbs.each_ref().map(|db| db.pool_id(Role::Writing));
    let [first, second] = dbs;
    let registry = Registry::new()
        .with_default_roles(main, spare)
        .connect_named(Base::ROOT, ONE, "main", first)
        .connect_named(Base::ROOT, ONE, "spare", second);
    let writing = registry.route(Base::ROOT, &Scope::new()).unwrap();
    assert_eq!((writing.role(), writing.pool_id()), (main, ids[0]));
    assert!(!writing.is_preventing_writes());
    let reading = Scope::new().role(spare);
    let reading = registry.route(Base::ROOT, &reading).unwrap();
    assert_eq!((reading.role(), reading.pool_id()), (spare, ids[1]));
    assert!(reading.is_preventing_writes());
    assert_eq!(registry.pool_ids(Some(main)), [ids[0]]);
    assert_eq!(registry.pool_ids(Some(spare)), [ids[1]]);
    assert_eq!(registry.pool_ids(None), ids);

    // `connect` gives the writing role its database, `connect_named` the reading one.
    let (first, second) = (memory().await, memory().await);
    let id = second.pool_id(Role::Writing);
    let registry = Registry::new()
        .with_default_roles(Role::Writing, spare)
        .connect(Base::ROOT, ONE, first)
        .connect_named(Base::ROOT, ONE, "spare", second)
        .connect(Base::ROOT, TWO, memory().await);
    let on = |shard| registry.route(Base::ROOT, &Scope::new().shard(shard).role(spare));
    assert_eq!(on(ONE).unwrap().pool_id(), id);
    // A shard where nothing is connected under the name does not read the writing database instead.
    let refused = on(TWO).err().unwrap();
    assert!(
        matches!(&refused, Error::ConnectionNotDefined { role, shard, .. } if role == "spare" && shard == "two"),
        "{refused:?}"
    );
}

/// `disconnect_all!` closes the databases of named roles too.
#[tokio::test]
async fn a_named_roles_pool_is_disconnected_with_the_others() {
    let db = memory().await;
    count_one(&db).await;
    let registry = Registry::new().connect_named(Base::ROOT, ONE, "secondary", db);
    assert_eq!(registry.disconnect_all().await, 1);
}

async fn count_one(db: &Db) {
    raw::execute("SELECT 1").run().on(db).await.unwrap();
}

/// Rails `connected_to_many([ActiveRecord::Base], ..)` is a `NotImplementedError`: the root has every base under it.
#[tokio::test]
async fn a_scope_cannot_name_the_root_among_its_bases() {
    let animals = Base("Animals");
    let registry = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, memory().await)
        .connect(animals, ShardKey::DEFAULT, memory().await);
    let scopes = [
        Scope::new().on(&[Base::ROOT]).role(Role::Reading),
        Scope::new().on(&[animals, Base::ROOT]).shard(ONE),
        Scope::new()
            .on(&[Base::ROOT])
            .preventing_writes(true)
            .role(Role::Writing),
    ];
    for scope in &scopes {
        for base in [Base::ROOT, animals] {
            let refused = registry.route(base, scope).err().unwrap();
            assert!(
                matches!(&refused, Error::Configuration(text) if text.contains("connected_to(role, shard)")),
                "{refused:?}"
            );
        }
    }
    // Rails `ActiveRecord::Base.prohibit_shard_swapping` holds for every class.
    let locked = Scope::new().on(&[Base::ROOT]).prohibit_shard_swapping();
    registry.route(animals, &locked).unwrap();
    registry.route(animals, &locked.shard(ONE)).err().unwrap();
    // The selector's `class_name: "ActiveRecord::Base"` is Rails' default: every base.
    let selector = ShardSelector::new(|| ShardKey::DEFAULT).on(&[Base::ROOT]);
    assert!(selector.scope().shard_swapping_prohibited(animals));
    registry.route(animals, &selector.scope()).unwrap();
}

/// Rails `with_lock` under `while_preventing_writes`: a locking read is refused as a write is.
#[tokio::test]
async fn with_lock_is_refused_where_writes_are() {
    for db in dbs("own_rt_lock").await {
        run(&db, ADD).await;
        let entry = Entry::query().first().on(&db).await.unwrap().unwrap();
        let registry = Registry::new().connect(Base::ROOT, ShardKey::DEFAULT, db.clone());
        let scope = Scope::new().preventing_writes(true);
        let guarded = registry.route(Base::ROOT, &scope).unwrap();
        let sent = statements(&db);
        let (in_block, nested) = guarded
            .transaction::<_, _, Error>(async |_| {
                let ran = async |_: &Current, _: Entry| Ok::<_, Error>(());
                let current = Current::get()?;
                let in_block = current.with_lock(&entry, TxOptions::new(), ran).await;
                let nested = current
                    .transaction(async |inner| inner.with_lock(&entry, TxOptions::new(), ran).await)
                    .await;
                Ok((in_block, nested))
            })
            .await
            .unwrap();
        for refused in [in_block, nested] {
            assert!(
                matches!(refused, Err(Error::ReadOnly { .. })),
                "{:?}: {refused:?}",
                db.dialect()
            );
        }
        assert_eq!(sent.count("SELECT"), 0, "{:?}", sent.all());
    }
}
