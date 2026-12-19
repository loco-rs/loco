//! Unit NA (D194): the through writers read the link with its scope. Runs on SQLite always and on
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §96 is `guide_na_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::write::Graph;

/// `has_one :current_membership` (a scope on `kind`), `has_one :club, through: :current_membership`.
#[model(table_name = "na_members")]
#[has_one(current: Membership, foreign_key = member_id, scope = |q| q.filter(Membership::kind.eq(1)))]
#[has_one(club: Club, through = current, source = club)]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

#[model(table_name = "na_memberships")]
#[belongs_to(club: Club, foreign_key = club_id)]
pub struct Membership {
    pub id: Id<Membership>,
    pub member_id: i64,
    pub club_id: Id<Club>,
    pub kind: i32,
}

#[model(table_name = "na_clubs")]
pub struct Club {
    pub id: Id<Club>,
    pub name: String,
}

/// `has_many :items, inverse_of: :owner` with `accepts_nested_attributes_for :items`; the second
/// relation is the same without `inverse_of`.
#[model(table_name = "na_owners", params)]
#[has_many(items: Item, foreign_key = owner_id, inverse_of = owner, nested)]
#[has_many(plain_items: Item, foreign_key = owner_id, nested)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

/// `belongs_to :owner, inverse_of: :items` and `validates_presence_of :owner`.
#[model(table_name = "na_items", params)]
#[belongs_to(owner: Owner, foreign_key = owner_id, inverse_of = items)]
pub struct Item {
    pub id: Id<Item>,
    #[validate(presence)]
    pub owner_id: Option<Id<Owner>>,
    pub label: String,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE na_members (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE na_memberships (id INTEGER PRIMARY KEY AUTOINCREMENT, member_id INTEGER NOT NULL, club_id INTEGER NOT NULL, kind INTEGER NOT NULL)",
    "CREATE TABLE na_clubs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE na_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE na_items (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER, label TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS na_items",
    "DROP TABLE IF EXISTS na_owners",
    "DROP TABLE IF EXISTS na_memberships",
    "DROP TABLE IF EXISTS na_members",
    "DROP TABLE IF EXISTS na_clubs",
    "CREATE TABLE na_members (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE na_memberships (id bigserial PRIMARY KEY, member_id bigint NOT NULL, club_id bigint NOT NULL, kind integer NOT NULL)",
    "CREATE TABLE na_clubs (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE na_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE na_items (id bigserial PRIMARY KEY, owner_id bigint, label text NOT NULL)",
];

async fn kinds(member: &Member, tx: &Transaction<'_>) -> Result<Vec<(i32, i64)>> {
    let rows = Membership::query()
        .filter(Membership::member_id.eq(*member.id.get()))
        .order(Membership::id)
        .all()
        .on(tx)
        .await?;
    Ok(rows.iter().map(|m| (m.kind, *m.club_id.get())).collect())
}

async fn guide_na_page(db: &Db) -> Result<()> {
    db.transaction(async |tx| {
        let (a, b, c) = (
            Club::new().set(Club::name, "a").create().on(tx).await?,
            Club::new().set(Club::name, "b").create().on(tx).await?,
            Club::new().set(Club::name, "c").create().on(tx).await?,
        );
        let member = Member::new()
            .set(Member::name, "groucho")
            .create()
            .on(tx)
            .await?;
        // A row of another kind sits beside the one `current` reaches.
        Membership::new()
            .set(Membership::member_id, *member.id.get())
            .set(Membership::club_id, a.id)
            .set(Membership::kind, 0)
            .create()
            .on(tx)
            .await?;
        Membership::new()
            .set(Membership::member_id, *member.id.get())
            .set(Membership::club_id, a.id)
            .set(Membership::kind, 1)
            .create()
            .on(tx)
            .await?;

        // `member.club = b` retargets the `kind = 1` row and leaves the other alone.
        member.assoc(Member::club).set(&b).on(tx).await?;
        assert_eq!(
            kinds(&member, tx).await?,
            [(0, *a.id.get()), (1, *b.id.get())]
        );
        assert_eq!(
            member
                .related(Member::club)
                .first()
                .on(tx)
                .await?
                .map(|c| c.name),
            Some("b".into())
        );

        // `member.club = nil` destroys the `kind = 1` row only.
        assert!(member.assoc(Member::club).clear().on(tx).await?);
        assert_eq!(kinds(&member, tx).await?, [(0, *a.id.get())]);
        assert_eq!(
            member
                .related(Member::club)
                .first()
                .on(tx)
                .await?
                .map(|c| c.name),
            None
        );

        // A new join row carries the scope's `kind = 1`.
        member.assoc(Member::club).set(&c).on(tx).await?;
        assert_eq!(
            kinds(&member, tx).await?,
            [(0, *a.id.get()), (1, *c.id.get())]
        );

        // A nested child of a relation declared with `inverse_of` has its owner before the
        // owner is stored, so `validates_presence_of :owner` holds; without `inverse_of` it
        // does not.
        let items = || vec![ItemParams::new().label("a"), ItemParams::new().label("b")];
        let owner = Graph::create(Owner::new().set(Owner::name, "o"))
            .nested(Owner::items, items())
            .save()
            .on(tx)
            .await?;
        assert_eq!(owner.related(Owner::items).count().on(tx).await?, 2);
        let blank = Graph::create(Owner::new().set(Owner::name, "p"))
            .nested(Owner::plain_items, items())
            .save()
            .on(tx)
            .await
            .unwrap_err();
        let Error::Validation(errors) = blank else {
            panic!("expected a validation error");
        };
        assert_eq!(
            errors.iter().collect::<Vec<_>>(),
            [("plain_items.owner_id", "can't be blank")]
        );
        // A child with no owner and no parent is blank on its own key.
        let Error::Validation(errors) = Item::new()
            .set(Item::label, "x")
            .create()
            .on(tx)
            .await
            .unwrap_err()
        else {
            panic!("expected a validation error");
        };
        assert_eq!(
            errors.iter().collect::<Vec<_>>(),
            [("owner_id", "can't be blank")]
        );
        Ok::<_, Error>(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_na_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("na_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_na_page(&db).await
}
