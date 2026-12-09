//! Migrations (Loco owns the schema) and the models of the library app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateLibrary;

impl Change for CreateLibrary {
    fn change(&self, s: &mut Schema) {
        s.create_table("branches", |t| {
            t.id();
            t.string("code").limit(8);
            t.string("name").limit(64);
            t.unique("code");
        });
        s.create_table("patrons", |t| {
            t.id();
            t.big_integer("branch_id");
            t.string("card_no").limit(16);
            t.string("name").limit(64);
            t.string("email").limit(128).null();
            t.string("status").limit(10).default("active");
            t.date("joined_on");
            t.decimal("fines", 8, 2).default(0);
            t.timestamps();
            t.unique("card_no");
            t.foreign_key("branch_id", "branches", "id");
            t.check(
                "chk_patrons_status",
                "status IN ('active','suspended','expired')",
            );
        });
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(64);
        });
        s.create_table("titles", |t| {
            t.id();
            t.char("isbn", 13);
            t.string("title").limit(128);
            t.small_integer("published_year");
            t.char("language", 2);
            t.json("subjects").null();
            t.unique("isbn");
        });
        s.create_table("authorships", |t| {
            t.big_integer("title_id");
            t.big_integer("author_id");
            t.string("role").limit(12).default("author");
            t.primary_key(&["title_id", "author_id"][..]);
            t.foreign_key("title_id", "titles", "id");
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("copies", |t| {
            t.id();
            t.big_integer("title_id");
            t.big_integer("branch_id");
            t.string("barcode").limit(16);
            t.string("status").limit(10).default("available");
            t.decimal("price", 8, 2);
            t.date("acquired_on");
            t.unique("barcode");
            t.foreign_key("title_id", "titles", "id");
            t.foreign_key("branch_id", "branches", "id");
            t.check(
                "chk_copies_status",
                "status IN ('available','on_loan','lost')",
            );
        });
        s.create_table("loans", |t| {
            t.id();
            t.big_integer("copy_id");
            t.big_integer("patron_id");
            t.timestamp("loaned_at");
            t.date("due_on");
            t.timestamp("returned_at").null();
            t.small_integer("renewals").default(0);
            t.foreign_key("copy_id", "copies", "id");
            t.foreign_key("patron_id", "patrons", "id");
            t.index("copy_id")
                .unique()
                .name("ux_loans_open_copy")
                .where_("returned_at IS NULL");
        });
        s.create_table("reservations", |t| {
            t.id();
            t.big_integer("title_id");
            t.big_integer("patron_id");
            t.timestamp("placed_at");
            t.string("status").limit(10).default("pending");
            t.unique(&["title_id", "patron_id"][..])
                .name("ux_reservations_pair");
            t.foreign_key("title_id", "titles", "id");
            t.foreign_key("patron_id", "patrons", "id");
            t.check(
                "chk_reservations_status",
                "status IN ('pending','ready','cancelled')",
            );
        });
        s.create_table("fines", |t| {
            t.id();
            t.big_integer("loan_id");
            t.decimal("amount", 8, 2);
            t.boolean("paid").default(false);
            t.unique("loan_id");
            t.foreign_key("loan_id", "loans", "id");
            t.check("chk_fines_amount", "amount > 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_library", CreateLibrary),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Branch {
    pub id: Id<Branch>,
    pub code: String,
    pub name: String,
}

#[model]
#[has_many(loans: Loan, foreign_key = patron_id)]
pub struct Patron {
    pub id: Id<Patron>,
    pub branch_id: i64,
    pub card_no: String,
    pub name: String,
    pub email: Option<String>,
    pub status: String,
    pub joined_on: Date,
    pub fines: Decimal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
pub struct Title {
    pub id: Id<Title>,
    pub isbn: String,
    pub title: String,
    pub published_year: i16,
    pub language: String,
    pub subjects: Option<Json<Vec<String>>>,
}

#[model(key = (title_id, author_id))]
pub struct Authorship {
    pub title_id: i64,
    pub author_id: i64,
    pub role: String,
}

#[model(table = "copies")]
pub struct BookCopy {
    pub id: Id<BookCopy>,
    pub title_id: i64,
    pub branch_id: i64,
    pub barcode: String,
    pub status: String,
    pub price: Decimal,
    pub acquired_on: Date,
}

#[model]
pub struct Loan {
    pub id: Id<Loan>,
    pub copy_id: i64,
    pub patron_id: i64,
    pub loaned_at: Timestamp,
    pub due_on: Date,
    pub returned_at: Option<Timestamp>,
    pub renewals: i16,
}

#[model]
pub struct Reservation {
    pub id: Id<Reservation>,
    pub title_id: i64,
    pub patron_id: i64,
    pub placed_at: Timestamp,
    pub status: String,
}

#[model]
pub struct Fine {
    pub id: Id<Fine>,
    pub loan_id: i64,
    pub amount: Decimal,
    pub paid: bool,
}
