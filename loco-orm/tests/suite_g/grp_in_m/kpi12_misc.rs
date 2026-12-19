//! KPI 12: polymorphic, self-referential and `touch` relations; rollback, savepoints,
//! isolation; acquire, raw execute, statement timeout; column comparison, subquery, tuple,
//! raw, JSON path and array filters; schema check. Executed under the contexts of the
//! maturity space on SQLite and PostgreSQL (when `ORM_PG_URL` is set).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use loco_orm::exec::Transact;
use loco_orm::expr::JsonPath;
use loco_orm::migrate::DriftKind;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{alias, raw, ConnectOptions, Dialect, Isolation, Json, TxOptions};
use serde_json::json;

#[model(table_name = "km_owners")]
#[has_many(notes: Note)]
#[has_many(comments: Comment, as = commentable)]
#[has_one(badge: Badge, as = badgeable)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "km_notes")]
#[belongs_to(owner: Owner, touch)]
#[has_many(comments: Comment, as = commentable)]
pub struct Note {
    pub id: Id<Note>,
    pub owner_id: Id<Owner>,
    pub body: String,
    pub qty: i32,
    pub min_qty: i32,
    pub meta: Json<serde_json::Value>,
}

#[model(table_name = "km_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
    #[polymorphic(Owner, Note)]
    pub commentable: Commentable,
}

#[model(table_name = "km_badges")]
pub struct Badge {
    pub id: Id<Badge>,
    pub label: String,
    #[polymorphic(Owner, Note)]
    pub badgeable: Badgeable,
}

#[model(table_name = "km_staff")]
#[belongs_to(manager: Staff, foreign_key = manager_id)]
#[has_many(reports: Staff, foreign_key = manager_id)]
pub struct Staff {
    pub id: Id<Staff>,
    pub manager_id: Option<Id<Staff>>,
    pub name: String,
}

alias!(pub Boss = Staff as "bosses");

/// A model whose table is never created.
#[model(table_name = "km_ghosts")]
pub struct Ghost {
    pub id: Id<Ghost>,
    pub name: String,
}

/// PostgreSQL only: an array column.
#[model(table_name = "km_tagged")]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub name: String,
    pub tags: Vec<String>,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE km_owners (id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE km_notes (id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL, \
     body TEXT NOT NULL, qty INTEGER NOT NULL, min_qty INTEGER NOT NULL, meta TEXT NOT NULL)",
    "CREATE TABLE km_comments (id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL, \
     commentable_type TEXT NOT NULL, commentable_id INTEGER NOT NULL)",
    "CREATE TABLE km_badges (id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL, \
     badgeable_type TEXT NOT NULL, badgeable_id INTEGER NOT NULL)",
    "CREATE TABLE km_staff (id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT, manager_id INTEGER, \
     name TEXT NOT NULL)",
];
const PG_DDL: [&str; 6] = [
    "CREATE TABLE km_owners (id bigserial PRIMARY KEY, name text NOT NULL, \
     created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE km_notes (id bigserial PRIMARY KEY, owner_id bigint NOT NULL, \
     body text NOT NULL, qty integer NOT NULL, min_qty integer NOT NULL, meta jsonb NOT NULL)",
    "CREATE TABLE km_comments (id bigserial PRIMARY KEY, body text NOT NULL, \
     commentable_type text NOT NULL, commentable_id bigint NOT NULL)",
    "CREATE TABLE km_badges (id bigserial PRIMARY KEY, label text NOT NULL, \
     badgeable_type text NOT NULL, badgeable_id bigint NOT NULL)",
    "CREATE TABLE km_staff (id bigserial PRIMARY KEY, manager_id bigint, name text NOT NULL)",
    "CREATE TABLE km_tagged (id bigserial PRIMARY KEY, name text NOT NULL, tags text[] NOT NULL)",
];

async fn setup(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
}

async fn clear(
    ex: &(impl Writes<Owner> + Writes<Note> + Writes<Comment> + Writes<Badge> + Writes<Staff>),
) -> Result<()> {
    Comment::query().all_rows().delete_all().on(ex).await?;
    Badge::query().all_rows().delete_all().on(ex).await?;
    Note::query().all_rows().delete_all().on(ex).await?;
    Owner::query().all_rows().delete_all().on(ex).await?;
    Staff::query().all_rows().delete_all().on(ex).await?;
    Ok(())
}

fn owner_names(rows: Vec<Owner>) -> Vec<String> {
    rows.into_iter().map(|o| o.name).collect()
}

fn bodies(rows: Vec<Note>) -> Vec<String> {
    rows.into_iter().map(|n| n.body).collect()
}

/// Every feature that runs on any executor, once, over rows it seeds itself.
async fn battery(
    ex: &(impl Transact
          + Writes<Owner>
          + Writes<Note>
          + Writes<Comment>
          + Writes<Badge>
          + Writes<Staff>),
) -> Result<()> {
    clear(ex).await?;
    let ann = Owner::new().set(Owner::name, "ann").create().on(ex).await?;
    let bob = Owner::new().set(Owner::name, "bob").create().on(ex).await?;
    let _cara = Owner::new()
        .set(Owner::name, "cara")
        .create()
        .on(ex)
        .await?;
    let n1 = Note::new()
        .set(Note::owner_id, ann.id)
        .set(Note::body, "a")
        .set(Note::qty, 5)
        .set(Note::min_qty, 3)
        .set(Note::meta, Json(json!({"k": "x", "n": 1})))
        .create()
        .on(ex)
        .await?;
    let n2 = Note::new()
        .set(Note::owner_id, ann.id)
        .set(Note::body, "b")
        .set(Note::qty, 2)
        .set(Note::min_qty, 4)
        .set(Note::meta, Json(json!({"k": "y"})))
        .create()
        .on(ex)
        .await?;
    let _n3 = Note::new()
        .set(Note::owner_id, bob.id)
        .set(Note::body, "c")
        .set(Note::qty, 7)
        .set(Note::min_qty, 7)
        .set(Note::meta, Json(json!({"k": "x"})))
        .create()
        .on(ex)
        .await?;

    // filter.column_cmp: a column against another column of the same row.
    let over = Note::filter(Note::qty.gt(Note::min_qty))
        .order(Note::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(bodies(over), ["a"]);
    let at_least = Note::filter(Note::qty.ge(Note::min_qty))
        .order(Note::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(bodies(at_least), ["a", "c"]);

    // filter.exists_subquery: correlated, and its negation.
    let has_notes = || {
        Note::query()
            .correlate::<Owner>()
            .filter(Note::owner_id.eq(Owner::id))
    };
    let with = Owner::filter(exists(has_notes()))
        .order(Owner::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(owner_names(with), ["ann", "bob"]);
    let without = Owner::filter(not_exists(has_notes())).all().on(ex).await?;
    assert_eq!(owner_names(without), ["cara"]);

    // filter.in_subquery
    let big = Owner::filter(
        Owner::id.in_query(Note::query().filter(Note::qty.gt(6)).select(Note::owner_id)),
    )
    .all()
    .on(ex)
    .await?;
    assert_eq!(owner_names(big), ["bob"]);
    let none_big = Owner::filter(
        Owner::id.not_in_query(Note::query().filter(Note::qty.gt(6)).select(Note::owner_id)),
    )
    .order(Owner::id)
    .all()
    .on(ex)
    .await?;
    assert_eq!(owner_names(none_big), ["ann", "cara"]);

    // filter.tuple_in
    let pairs = Note::filter((Note::owner_id, Note::body).in_list([
        (ann.id, "a".to_owned()),
        (bob.id, "c".to_owned()),
        (ann.id, "c".to_owned()),
    ]))
    .order(Note::id)
    .all()
    .on(ex)
    .await?;
    assert_eq!(bodies(pairs), ["a", "c"]);

    // filter.raw: a raw fragment with a bind inside a typed query.
    let odd = Note::filter(raw::condition("qty % 2 = ?").bind(1_i64))
        .order(Note::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(bodies(odd), ["a", "c"]);

    // filter.json_path
    let by_key = Note::filter(Note::meta.text_at(&["k"]).eq("x"))
        .order(Note::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(bodies(by_key), ["a", "c"]);
    let by_num = Note::filter(Note::meta.number_at(&["n"]).eq(1.0))
        .all()
        .on(ex)
        .await?;
    assert_eq!(bodies(by_num), ["a"]);

    // rel.poly_has_many: comments on an owner and on a note, from the owning side.
    Comment::new()
        .set(Comment::body, "c1")
        .set(Comment::commentable, ann.id)
        .create()
        .on(ex)
        .await?;
    Comment::new()
        .set(Comment::body, "c2")
        .set(Comment::commentable, n1.id)
        .create()
        .on(ex)
        .await?;
    Comment::new()
        .set(Comment::body, "c3")
        .set(Comment::commentable, Commentable::Note(n2.id))
        .create()
        .on(ex)
        .await?;
    let on_ann = ann.related(Owner::comments).all().on(ex).await?;
    assert_eq!(on_ann.len(), 1);
    assert_eq!(on_ann[0].body, "c1");
    let on_n1 = n1.related(Note::comments).all().on(ex).await?;
    assert_eq!(on_n1.len(), 1);
    assert_eq!(on_n1[0].body, "c2");
    assert!(bob.related(Owner::comments).all().on(ex).await?.is_empty());

    // rel.poly_belongs_to: the reference reads as the enum, loads, and filters by target.
    let loaded = Comment::query()
        .includes(Comment::commentable)
        .order(Comment::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(loaded.len(), 3);
    match loaded[0].commentable() {
        CommentableRecord::Owner(o) => assert_eq!(o.name, "ann"),
        CommentableRecord::Note(_) => panic!("c1 is on an owner"),
    }
    match loaded[1].commentable() {
        CommentableRecord::Note(n) => assert_eq!(n.body, "a"),
        CommentableRecord::Owner(_) => panic!("c2 is on a note"),
    }
    assert_eq!(loaded[2].commentable, Commentable::Note(n2.id));
    assert_eq!(
        Comment::filter(Comment::commentable.is_a::<Note>())
            .count()
            .on(ex)
            .await?,
        2
    );
    assert_eq!(
        Comment::filter(Comment::commentable.eq(Commentable::Owner(ann.id)))
            .count()
            .on(ex)
            .await?,
        1
    );

    // rel.poly_has_one
    Badge::new()
        .set(Badge::label, "gold")
        .set(Badge::badgeable, ann.id)
        .create()
        .on(ex)
        .await?;
    let badge = ann.related(Owner::badge).first().on(ex).await?;
    assert_eq!(badge.map(|b| b.label.clone()), Some("gold".to_owned()));
    assert!(bob.related(Owner::badge).first().on(ex).await?.is_none());

    // rel.self_ref: a model joined to itself under an alias, and the has_many side.
    let ceo = Staff::new().set(Staff::name, "ceo").create().on(ex).await?;
    let lead = Staff::new()
        .set(Staff::name, "lead")
        .set(Staff::manager_id, Some(ceo.id))
        .create()
        .on(ex)
        .await?;
    Staff::new()
        .set(Staff::name, "dev")
        .set(Staff::manager_id, Some(lead.id))
        .create()
        .on(ex)
        .await?;
    let pairs: Vec<(String, String)> = Staff::query()
        .join_alias::<Boss, _, _>(Staff::manager)
        .order(Staff::id)
        .select((Staff::name, Boss::col(Staff::name)))
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        pairs,
        [("lead", "ceo"), ("dev", "lead")].map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    let reports = ceo.related(Staff::reports).all().on(ex).await?;
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].name, "lead");
    let boss = lead.related(Staff::manager).first().on(ex).await?;
    assert_eq!(boss.map(|b| b.name), Some("ceo".to_owned()));

    // tx.rollback: an Err from the block undoes its writes; an Ok keeps them.
    let undone: Result<()> = ex
        .transaction(async |t| -> Result<()> {
            Owner::new().set(Owner::name, "tmp").create().on(t).await?;
            assert_eq!(Owner::filter(Owner::name.eq("tmp")).count().on(t).await?, 1);
            Err(Error::aborted::<Owner>(Op::Create))
        })
        .await;
    assert!(undone.is_err());
    assert_eq!(
        Owner::filter(Owner::name.eq("tmp")).count().on(ex).await?,
        0
    );
    let kept: Result<()> = ex
        .transaction(async |t| -> Result<()> {
            Owner::new().set(Owner::name, "kept").create().on(t).await?;
            Ok(())
        })
        .await;
    kept?;
    assert_eq!(
        Owner::filter(Owner::name.eq("kept")).count().on(ex).await?,
        1
    );

    clear(ex).await
}

/// Features that need the pool handle itself (a `Db`).
async fn db_only(db: &Db) -> Result<()> {
    clear(db).await?;

    // rel.touch: a write on the child moves the parent's updated_at, not another parent's.
    // (Inside a transaction the touch is flushed at its commit, so this runs on the pool.)
    let t_ann = Owner::new()
        .set(Owner::name, "t-ann")
        .create()
        .on(db)
        .await?;
    let t_bob = Owner::new()
        .set(Owner::name, "t-bob")
        .create()
        .on(db)
        .await?;
    let note = Note::new()
        .set(Note::owner_id, t_ann.id)
        .set(Note::body, "t")
        .set(Note::qty, 1)
        .set(Note::min_qty, 1)
        .set(Note::meta, Json(json!({})))
        .create()
        .on(db)
        .await?;
    let ann_before = Owner::find(t_ann.id).on(db).await?.updated_at;
    let bob_before = Owner::find(t_bob.id).on(db).await?.updated_at;
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    note.clone()
        .change()
        .set(Note::qty, 2)
        .update()
        .on(db)
        .await?;
    let ann_after = Owner::find(t_ann.id).on(db).await?.updated_at;
    assert!(ann_after > ann_before);
    assert_eq!(Owner::find(t_bob.id).on(db).await?.updated_at, bob_before);
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    note.destroy().on(db).await?;
    assert!(Owner::find(t_ann.id).on(db).await?.updated_at > ann_after);
    clear(db).await?;

    // tx.rollback with an explicit guard: rollback, then a dropped guard.
    let tx = db.begin().await?;
    Owner::new()
        .set(Owner::name, "guarded")
        .create()
        .on(&tx)
        .await?;
    tx.rollback().await?;
    assert_eq!(
        Owner::filter(Owner::name.eq("guarded"))
            .count()
            .on(db)
            .await?,
        0
    );
    {
        let tx = db.begin().await?;
        Owner::new()
            .set(Owner::name, "dropped")
            .create()
            .on(&tx)
            .await?;
    }
    assert_eq!(
        Owner::filter(Owner::name.eq("dropped"))
            .count()
            .on(db)
            .await?,
        0
    );

    // tx.savepoint: an inner block that fails undoes only itself.
    let kept: Result<()> = db
        .transaction(async |tx| -> Result<()> {
            Owner::new()
                .set(Owner::name, "outer")
                .create()
                .on(tx)
                .await?;
            let inner: Result<()> = tx
                .transaction(async |sp| -> Result<()> {
                    Owner::new()
                        .set(Owner::name, "inner-lost")
                        .create()
                        .on(sp)
                        .await?;
                    Err(Error::aborted::<Owner>(Op::Create))
                })
                .await;
            assert!(inner.is_err());
            tx.transaction(async |sp| -> Result<()> {
                Owner::new()
                    .set(Owner::name, "inner-kept")
                    .create()
                    .on(sp)
                    .await?;
                Ok(())
            })
            .await?;
            // A named savepoint: roll back to it, keep it open, write again, release it.
            let sp = tx.savepoint("first").await?;
            Owner::new()
                .set(Owner::name, "tried")
                .create()
                .on(&sp)
                .await?;
            sp.rollback_to().await?;
            Owner::new()
                .set(Owner::name, "retried")
                .create()
                .on(&sp)
                .await?;
            sp.release().await?;
            Ok(())
        })
        .await;
    kept?;
    let names = Owner::query()
        .order(Owner::id)
        .select(Owner::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(names, ["outer", "inner-kept", "retried"]);

    // conn.raw_execute: affected rows, with binds.
    let changed = match db.dialect() {
        Dialect::Sqlite => raw::execute("UPDATE km_owners SET name = ? WHERE name = ?"),
        _ => raw::execute("UPDATE km_owners SET name = $1 WHERE name = $2"),
    }
    .bind("renamed".to_owned())
    .bind("outer".to_owned())
    .run()
    .on(db)
    .await?;
    assert_eq!(changed, 1);
    assert_eq!(
        Owner::filter(Owner::name.eq("renamed"))
            .count()
            .on(db)
            .await?,
        1
    );
    let none = raw::execute("DELETE FROM km_owners WHERE 1 = 0")
        .run()
        .on(db)
        .await?;
    assert_eq!(none, 0);

    // conn.acquire: one dedicated connection runs typed and raw statements, then goes back.
    {
        let conn = db.acquire().await?;
        assert_eq!(Owner::query().count().on(&conn).await?, 3);
        Owner::new()
            .set(Owner::name, "on-conn")
            .create()
            .on(&conn)
            .await?;
        let n = raw::execute("DELETE FROM km_owners WHERE name = 'on-conn'")
            .run()
            .on(&conn)
            .await?;
        assert_eq!(n, 1);
    }
    assert_eq!(Owner::query().count().on(db).await?, 3);

    clear(db).await?;

    // model.check_schema: the models against the tables, and one without a table.
    assert_eq!(db.check_schema::<Owner>().await?, []);
    assert_eq!(db.check_schema::<Note>().await?, []);
    assert_eq!(db.check_schema::<Comment>().await?, []);
    assert_eq!(db.check_schema::<Badge>().await?, []);
    assert_eq!(db.check_schema::<Staff>().await?, []);
    let ghost = db.check_schema::<Ghost>().await?;
    assert_eq!(ghost.len(), 1);
    assert_eq!(ghost[0].kind, DriftKind::MissingTable);
    Ok(())
}

/// PostgreSQL only: `filter.array_contains`.
async fn pg_array(db: &Db) -> Result<()> {
    Tagged::query().all_rows().delete_all().on(db).await?;
    Tagged::new()
        .set(Tagged::name, "mug")
        .set(Tagged::tags, ["kitchen", "gift"])
        .create()
        .on(db)
        .await?;
    Tagged::new()
        .set(Tagged::name, "rake")
        .set(Tagged::tags, ["garden"])
        .create()
        .on(db)
        .await?;
    let both = Tagged::filter(Tagged::tags.contains(["gift", "kitchen"]))
        .select(Tagged::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(both, ["mug"]);
    let all_three = Tagged::filter(Tagged::tags.contains(["gift", "garden"]))
        .count()
        .on(db)
        .await?;
    assert_eq!(all_three, 0);
    let any = Tagged::filter(Tagged::tags.overlaps(["garden", "gift"]))
        .count()
        .on(db)
        .await?;
    assert_eq!(any, 2);
    assert_eq!(db.check_schema::<Tagged>().await?, []);
    Tagged::query().all_rows().delete_all().on(db).await?;
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12m_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    if name != "stmt" && name != "tz" {
        // statement_timeout is PostgreSQL-only; SQLite rejects it
        let db = Db::connect_with(opts(ConnectOptions::new(&url)))
            .await
            .unwrap();
        setup(&db, &SQLITE_DDL).await;
        out.push(("sqlite", db));
    }
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("km_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        setup(&db, &PG_DDL).await;
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr;) => { battery($ex).await };
    ($ex:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x; $($rest)*) }).await
    };
}

#[tokio::test]
async fn m_pool() {
    for (d, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
        db_only(&db).await.unwrap();
        if d == "postgres" {
            pg_array(&db).await.unwrap();
        }
    }
}
#[tokio::test]
async fn m_tx() {
    for (_, db) in each_db("tx", |o| o).await {
        nest!(&db; t).unwrap();
    }
}
#[tokio::test]
async fn m_savepoint_d1() {
    for (_, db) in each_db("sp1", |o| o).await {
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn m_pool_size_1() {
    for (_, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
        db_only(&db).await.unwrap();
    }
}

// tx.isolation: PostgreSQL runs the battery at each level; SQLite refuses any level.
#[tokio::test]
async fn m_isolation() {
    for (d, db) in each_db("iso", |o| o).await {
        for level in [
            Isolation::ReadCommitted,
            Isolation::RepeatableRead,
            Isolation::Serializable,
        ] {
            let ran = db
                .transaction_with(
                    TxOptions::new().isolation(level),
                    async |tx| -> Result<()> {
                        assert_eq!(tx.isolation(), Some(level));
                        battery(tx).await
                    },
                )
                .await;
            if d == "postgres" {
                ran.unwrap();
            } else {
                assert!(
                    matches!(ran, Err(Error::TransactionIsolation(_))),
                    "{ran:?}"
                );
            }
        }
    }
}

// conn.statement_timeout (PostgreSQL): the battery stays far under a generous timeout, and a
// pg_sleep far over a short one reliably hits it.
#[tokio::test]
async fn m_stmt_timeout() {
    let long = |o: ConnectOptions| o.statement_timeout(Some(std::time::Duration::from_secs(20)));
    for (_, db) in each_db("stmt", long).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
    let short =
        |o: ConnectOptions| o.statement_timeout(Some(std::time::Duration::from_millis(100)));
    for (_, db) in each_db("stmt", short).await {
        let err = raw::query::<(i32,)>("SELECT 1 FROM pg_sleep(5)")
            .first()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
    }
}

#[tokio::test]
async fn m_pg_schema() {
    let Some(db) = common::pg("km_schema").await else {
        return;
    };
    setup(&db, &PG_DDL).await;
    battery(&db).await.unwrap();
    db_only(&db).await.unwrap();
}

// ---- the remaining contexts of the maturity space (D2026)

async fn full(d: &str, db: &Db) {
    battery(db).await.unwrap();
    nest!(db; t s1).unwrap();
    db_only(db).await.unwrap();
    if d == "postgres" {
        pg_array(db).await.unwrap();
    }
}

#[tokio::test]
async fn m_savepoint_d2() {
    for (_, db) in each_db("sp2", |o| o).await {
        nest!(&db; t s1 s2).unwrap();
    }
}

#[tokio::test]
async fn m_savepoint_d5() {
    for (_, db) in each_db("sp5", |o| o).await {
        nest!(&db; t s1 s2 s3 s4 s5).unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn m_rt_current_thread() {
    for (d, db) in each_db("rtc", |o| o).await {
        full(d, &db).await;
    }
}

#[tokio::test]
async fn m_sqlite_wal() {
    for (d, db) in each_db("wal", |o| o).await {
        if d != "sqlite" {
            continue;
        }
        let (mode,) = raw::query::<(String,)>("PRAGMA journal_mode = WAL")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mode, "wal");
        full(d, &db).await;
    }
}

#[tokio::test]
async fn m_sqlite_memory() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    setup(&db, &SQLITE_DDL).await;
    full("sqlite", &db).await;
}

#[tokio::test]
async fn m_tz_non_utc() {
    let tz = |o: ConnectOptions| {
        o.session_variable(
            "TimeZone",
            loco_orm::SessionValue::Text("Asia/Kolkata".into()),
        )
    };
    for (d, db) in each_db("tz", tz).await {
        if d != "postgres" {
            continue;
        }
        full(d, &db).await;
    }
}

#[tokio::test]
async fn m_stmt_cache_evict() {
    for (d, db) in each_db("evict", |o| o.statement_cache_capacity(8)).await {
        for i in 0..200i64 {
            let (n,) = raw::query::<(i64,)>(&format!("SELECT {i}"))
                .first()
                .on(&db)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(n, i);
        }
        full(d, &db).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn m_cancel() {
    // a transaction future dropped after k polls rolls back and frees the only connection
    for (d, db) in each_db("cancel", |o| o.max_connections(1)).await {
        for k in 0..40u32 {
            let mut body = Box::pin(db.transaction(async |tx| -> Result<()> { battery(tx).await }));
            let mut polls = 0u32;
            std::future::poll_fn(|cx| {
                use std::future::Future;
                if polls >= k {
                    return std::task::Poll::Ready(());
                }
                polls += 1;
                match body.as_mut().poll(cx) {
                    std::task::Poll::Ready(r) => {
                        r.unwrap();
                        std::task::Poll::Ready(())
                    }
                    std::task::Poll::Pending => {
                        cx.waker().wake_by_ref();
                        std::task::Poll::Pending
                    }
                }
            })
            .await;
            drop(body);
        }
        full(d, &db).await;
    }
}
