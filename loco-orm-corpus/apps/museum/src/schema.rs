//! Museum (KPI 17 round 2, D1042): migrations and models. Galleries, artworks (STI discriminator
//! `kind`, status enum, lock version), loans, polymorphic notes.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateMuseum;

impl Change for CreateMuseum {
    fn change(&self, s: &mut Schema) {
        s.create_table("galleries", |t| {
            t.id();
            t.string("name").limit(40);
            t.integer("floor");
            t.integer("artworks_count").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("artworks", |t| {
            t.id();
            t.big_integer("gallery_id");
            t.string("title").limit(60);
            t.string("kind").limit(12);
            t.enum_text("status", ["draft", "on_view", "loaned", "retired"]);
            t.integer("year");
            t.integer("value");
            t.integer("lock_version").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.index(&["gallery_id"][..]);
            t.foreign_key("gallery_id", "galleries", "id");
        });
        s.create_table("loans", |t| {
            t.id();
            t.big_integer("artwork_id");
            t.string("borrower").limit(30);
            t.integer("days");
            t.foreign_key("artwork_id", "artworks", "id");
        });
        s.create_table("notes", |t| {
            t.id();
            t.morph("noteable");
            t.string("body").limit(60);
            t.timestamp("created_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000002, "create_museum", CreateMuseum),
    )
    .up()
    .await
    .expect("migrate");
}

#[db_enum(text)]
pub enum Status {
    Draft,
    OnView,
    Loaned,
    Retired,
}

#[model]
#[has_many(artworks: Artwork, dependent = delete)]
#[has_many(notes: Note, as = noteable, dependent = delete)]
pub struct Gallery {
    pub id: Id<Gallery>,
    pub name: String,
    pub floor: i32,
    pub artworks_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The class names stored in `artworks.kind` (Rails' `inheritance_column`).
#[db_enum]
pub enum Kind {
    #[stored("Painting")]
    Painting,
    #[stored("Sculpture")]
    Sculpture,
}

#[model(table_name = "artworks", sti(column = kind))]
#[belongs_to(gallery: Gallery, counter_cache = artworks_count, touch)]
#[has_many(loans: Loan, dependent = delete)]
#[has_many(notes: Note, as = noteable, dependent = delete)]
pub struct Artwork {
    pub id: Id<Artwork>,
    pub gallery_id: Id<Gallery>,
    pub title: String,
    pub kind: Option<Kind>,
    pub status: Status,
    pub year: i32,
    pub value: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "artworks", sti(column = kind, kinds = [Kind::Painting]))]
#[belongs_to(gallery: Gallery, counter_cache = artworks_count, touch)]
pub struct Painting {
    pub id: Id<Painting>,
    pub gallery_id: Id<Gallery>,
    pub title: String,
    pub kind: Kind,
    pub status: Status,
    pub year: i32,
    pub value: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "artworks", sti(column = kind, kinds = [Kind::Sculpture]))]
#[belongs_to(gallery: Gallery, counter_cache = artworks_count, touch)]
pub struct Sculpture {
    pub id: Id<Sculpture>,
    pub gallery_id: Id<Gallery>,
    pub title: String,
    pub kind: Kind,
    pub status: Status,
    pub year: i32,
    pub value: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What an `artworks` row is, as Rails' `Artwork.find` answers.
#[sti_enum(base = Artwork, kind = Kind, column = kind)]
pub enum AnyArtwork {
    #[base]
    Artwork(Artwork),
    Painting(Painting),
    Sculpture(Sculpture),
}

#[model]
#[belongs_to(artwork: Artwork)]
pub struct Loan {
    pub id: Id<Loan>,
    pub artwork_id: Id<Artwork>,
    pub borrower: String,
    pub days: i32,
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Gallery, Artwork)]
    pub noteable: Noteable,
    pub body: String,
    pub created_at: Timestamp,
}

/// Scopes with arguments.
impl Artwork {
    pub fn on_view() -> Cond<Artwork> {
        Artwork::status.eq(Status::OnView)
    }
    pub fn older_than(year: i32) -> Cond<Artwork> {
        Artwork::year.lt(year)
    }
    pub fn worth_at_least(v: i32) -> Cond<Artwork> {
        Artwork::value.ge(v)
    }
    pub fn in_gallery(g: i64) -> Cond<Artwork> {
        Artwork::gallery_id.eq(Id::<Gallery>::new(g))
    }
    pub fn between_years(a: i32, b: i32) -> Cond<Artwork> {
        Artwork::year.ge(a) & Artwork::year.le(b)
    }
}
