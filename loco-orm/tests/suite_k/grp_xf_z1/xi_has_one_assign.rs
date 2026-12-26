//! `has_one` assignment of a new record: Rails `owner.badge = Badge.new(..)` removes the old
//! target as `dependent` says *before* it saves the new one (`has_one_association.rb` `replace`), so a
//! unique index on the key does not refuse the swap. `set_new` is that form; `create` (save first,
//! Rails `create_badge`) refuses it. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xi_owners")]
#[has_one(badge: Badge, dependent = delete)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "xi_badges")]
#[belongs_to(owner: Owner)]
#[has_one(crest: Crest, dependent = delete)]
pub struct Badge {
    pub id: Id<Badge>,
    pub owner_id: Id<Owner>,
    pub title: String,
}

#[model(table_name = "xi_crests")]
#[belongs_to(badge: Badge)]
pub struct Crest {
    pub id: Id<Crest>,
    pub badge_id: Id<Badge>,
    pub motto: String,
}

/// An owner whose `has_one` has no `dependent`.
#[model(table_name = "xi_looses")]
#[has_one(note: Note)]
pub struct Loose {
    pub id: Id<Loose>,
}

#[model(table_name = "xi_notes")]
#[belongs_to(loose: Loose)]
pub struct Note {
    pub id: Id<Note>,
    pub loose_id: Option<Id<Loose>>,
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let owner = Owner::new()
        .set(Owner::name, "Nova")
        .create()
        .on(db)
        .await?;
    let tin = owner
        .assoc(Owner::badge)
        .create(Badge::new().set(Badge::title, "Tin"))
        .on(db)
        .await?;
    tin.assoc(Badge::crest)
        .create(Crest::new().set(Crest::motto, "Dust"))
        .on(db)
        .await?;

    // Save first: the unique index on owner_id refuses the second badge, and nothing changes.
    let refused = owner
        .assoc(Owner::badge)
        .create(Badge::new().set(Badge::title, "Lead"))
        .on(db)
        .await;
    assert!(
        matches!(refused, Err(Error::UniqueViolation(_))),
        "{refused:?}"
    );
    assert_eq!(Badge::query().count().on(db).await?, 1);

    // Remove first: the old badge and (dependent) its crest go, the new one takes the key.
    let tungsten = owner
        .assoc(Owner::badge)
        .set_new(Badge::new().set(Badge::title, "Tungsten"))
        .on(db)
        .await?;
    assert_eq!(tungsten.owner_id, owner.id);
    assert_eq!(Badge::query().count().on(db).await?, 1);
    assert_eq!(Crest::query().count().on(db).await?, 0);
    let held = owner.related(Owner::badge).first().on(db).await?.unwrap();
    assert_eq!(held.title, "Tungsten");
    assert_ne!(held.id, tin.id);

    // With no current target it is a plain insert.
    let other = Owner::new()
        .set(Owner::name, "Orla")
        .create()
        .on(db)
        .await?;
    let first = other
        .assoc(Owner::badge)
        .set_new(Badge::new().set(Badge::title, "Iron"))
        .on(db)
        .await?;
    assert_eq!(first.title, "Iron");
    assert_eq!(Badge::query().count().on(db).await?, 2);

    // A rolled-back transaction takes the swap back.
    let r: Result<()> = db
        .transaction(async |tx| {
            owner
                .assoc(Owner::badge)
                .set_new(Badge::new().set(Badge::title, "Gold"))
                .on(tx)
                .await?;
            Err(Error::aborted::<Owner>(Op::Update))
        })
        .await;
    assert!(r.is_err());
    assert_eq!(
        owner
            .related(Owner::badge)
            .first()
            .on(db)
            .await?
            .unwrap()
            .title,
        "Tungsten"
    );

    // `build` writes nothing: the stored badge stays, and saving the new one is refused.
    let built = owner
        .assoc(Owner::badge)
        .build(Badge::new().set(Badge::title, "Silver"));
    assert_eq!(Badge::query().count().on(db).await?, 2);
    let refused = built.create().on(db).await;
    assert!(
        matches!(refused, Err(Error::UniqueViolation(_))),
        "{refused:?}"
    );

    // `build_replacing` is Rails' `build_badge`: the stored badge goes at once, the new one is
    // stored when it is saved.
    let built = owner
        .assoc(Owner::badge)
        .build_replacing(Badge::new().set(Badge::title, "Silver"))
        .on(db)
        .await?;
    assert!(owner.related(Owner::badge).first().on(db).await?.is_none());
    assert_eq!(Badge::query().count().on(db).await?, 1);
    let silver = built.create().on(db).await?;
    assert_eq!(
        (silver.owner_id, silver.title.as_str()),
        (owner.id, "Silver")
    );

    // Without `dependent` the old one is kept, with its key cleared.
    let loose = Loose::find(1).on(db).await?;
    let built = loose
        .assoc(Loose::note)
        .build_replacing(Note::new())
        .on(db)
        .await?;
    assert_eq!(Note::find(1).on(db).await?.loose_id, None);
    assert_eq!(built.create().on(db).await?.loose_id, Some(loose.id));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE xi_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xi_badges (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL REFERENCES xi_owners(id), title TEXT NOT NULL)",
            "CREATE UNIQUE INDEX ux_xi_badges_owner ON xi_badges (owner_id)",
            "CREATE TABLE xi_crests (id INTEGER PRIMARY KEY AUTOINCREMENT, badge_id INTEGER NOT NULL REFERENCES xi_badges(id), motto TEXT NOT NULL)",
            "CREATE TABLE xi_looses (id INTEGER PRIMARY KEY AUTOINCREMENT)",
            "CREATE TABLE xi_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, loose_id INTEGER)",
            "INSERT INTO xi_looses DEFAULT VALUES",
            "INSERT INTO xi_notes (loose_id) VALUES (1)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_has_one_assign: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_notes",
            "DROP TABLE IF EXISTS xi_looses",
            "DROP TABLE IF EXISTS xi_crests",
            "DROP TABLE IF EXISTS xi_badges",
            "DROP TABLE IF EXISTS xi_owners",
            "CREATE TABLE xi_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xi_badges (id bigserial PRIMARY KEY, owner_id bigint NOT NULL REFERENCES xi_owners(id), title text NOT NULL)",
            "CREATE UNIQUE INDEX ux_xi_badges_owner ON xi_badges (owner_id)",
            "CREATE TABLE xi_crests (id bigserial PRIMARY KEY, badge_id bigint NOT NULL REFERENCES xi_badges(id), motto text NOT NULL)",
            "CREATE TABLE xi_looses (id bigserial PRIMARY KEY)",
            "CREATE TABLE xi_notes (id bigserial PRIMARY KEY, loose_id bigint)",
            "INSERT INTO xi_looses DEFAULT VALUES",
            "INSERT INTO xi_notes (loose_id) VALUES (1)",
        ],
    )
    .await?;
    for table in [
        "xi_notes",
        "xi_looses",
        "xi_crests",
        "xi_badges",
        "xi_owners",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
