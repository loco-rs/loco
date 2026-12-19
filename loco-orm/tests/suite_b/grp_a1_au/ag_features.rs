//! `dependent = restrict_with_error` (unit AG, D392): a `destroy` of a parent that still has
//! children answers `Err(Error::Validation)` carrying Rails' base message, and changes nothing.
//! Runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §147 is `guide_restrict_with_error`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ag_firms")]
#[has_many(clients: Client, dependent = restrict_with_error)]
#[has_one(account: Account, dependent = restrict_with_error)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: String,
}

#[model(table_name = "ag_clients")]
#[belongs_to(firm: Firm)]
pub struct Client {
    pub id: Id<Client>,
    pub firm_id: Id<Firm>,
}

#[model(table_name = "ag_accounts")]
#[belongs_to(firm: Firm)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Id<Firm>,
}

/// `has_many :tags, through: :links, dependent: :restrict_with_error`.
#[model(table_name = "ag_docs")]
#[has_many(links: Link)]
#[has_many(tags: Tag, through = links, source = tag, dependent = restrict_with_error)]
pub struct Doc {
    pub id: Id<Doc>,
}

#[model(table_name = "ag_tags")]
pub struct Tag {
    pub id: Id<Tag>,
}

#[model(table_name = "ag_links")]
#[belongs_to(doc: Doc)]
#[belongs_to(tag: Tag)]
pub struct Link {
    pub id: Id<Link>,
    pub doc_id: Id<Doc>,
    pub tag_id: Id<Tag>,
}

const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE ag_docs (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE ag_tags (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE ag_links (id INTEGER PRIMARY KEY AUTOINCREMENT, doc_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
    "CREATE TABLE ag_firms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ag_clients (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER NOT NULL)",
    "CREATE TABLE ag_accounts (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 12] = [
    "DROP TABLE IF EXISTS ag_links",
    "DROP TABLE IF EXISTS ag_docs",
    "DROP TABLE IF EXISTS ag_tags",
    "CREATE TABLE ag_docs (id bigserial PRIMARY KEY)",
    "CREATE TABLE ag_tags (id bigserial PRIMARY KEY)",
    "CREATE TABLE ag_links (id bigserial PRIMARY KEY, doc_id bigint NOT NULL, tag_id bigint NOT NULL)",
    "DROP TABLE IF EXISTS ag_clients",
    "DROP TABLE IF EXISTS ag_accounts",
    "DROP TABLE IF EXISTS ag_firms",
    "CREATE TABLE ag_firms (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ag_clients (id bigserial PRIMARY KEY, firm_id bigint NOT NULL)",
    "CREATE TABLE ag_accounts (id bigserial PRIMARY KEY, firm_id bigint NOT NULL)",
];

/// `firm.destroy` with a client: false, `errors.full_messages` is Rails' text, the firm stays.
async fn guide_restrict_with_error(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let firm = Firm::new().set(Firm::name, "Acme").create().on(db).await?;
    // No dependents: the destroy goes through.
    Firm::new()
        .set(Firm::name, "Empty")
        .create()
        .on(db)
        .await?
        .destroy()
        .on(db)
        .await?;

    Client::new()
        .set(Client::firm_id, firm.id)
        .create()
        .on(db)
        .await?;
    let err = firm.clone().destroy().on(db).await.unwrap_err();
    let errors = err.validation().expect("a validation error");
    assert_eq!(
        errors.full_messages(),
        ["Cannot delete record because dependent clients exist"]
    );
    assert_eq!(Firm::query().count().on(db).await?, 1);
    assert_eq!(Client::query().count().on(db).await?, 1);

    // has_one: the singular wording.
    Client::filter(Client::firm_id.eq(firm.id))
        .delete_all()
        .on(db)
        .await?;
    Account::new()
        .set(Account::firm_id, firm.id)
        .create()
        .on(db)
        .await?;
    let err = firm.clone().destroy().on(db).await.unwrap_err();
    assert_eq!(
        err.validation()
            .expect("a validation error")
            .full_messages(),
        ["Cannot delete record because a dependent account exists"]
    );
    Account::filter(Account::firm_id.eq(firm.id))
        .delete_all()
        .on(db)
        .await?;
    firm.destroy().on(db).await?;
    assert_eq!(Firm::query().count().on(db).await?, 0);

    // through: the check runs on what the join reaches; a join row to a tag blocks, and none
    // lets the delete through.
    let doc = Doc::new().create().on(db).await?;
    let tag = Tag::new().create().on(db).await?;
    Link::new()
        .set(Link::doc_id, doc.id)
        .set(Link::tag_id, tag.id)
        .create()
        .on(db)
        .await?;
    let err = doc.clone().destroy().on(db).await.unwrap_err();
    assert_eq!(
        err.validation()
            .expect("a validation error")
            .full_messages(),
        ["Cannot delete record because dependent tags exist"]
    );
    assert_eq!(Doc::query().count().on(db).await?, 1);
    Link::filter(Link::doc_id.eq(doc.id))
        .delete_all()
        .on(db)
        .await?;
    doc.destroy().on(db).await?;
    assert_eq!(Doc::query().count().on(db).await?, 0);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    guide_restrict_with_error(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ag_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    guide_restrict_with_error(&db, &POSTGRES_DDL).await
}
