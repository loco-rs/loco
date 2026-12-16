//! Migrations and models, written from the guide alone.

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
            t.date("opened_on");
            t.unique("code");
        });
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(128);
            t.integer("born_year").null();
        });
        s.create_table("books", |t| {
            t.id();
            t.string("isbn").limit(13);
            t.string("title").limit(200);
            t.date("published_on").null();
            t.integer("copies_count").default(0);
            t.integer("loans_count").default(0);
            t.integer("lock_version").default(0);
            t.unique("isbn");
        });
        s.create_table("authorships", |t| {
            t.big_integer("book_id");
            t.big_integer("author_id");
            t.integer("position");
            t.primary_key(&["book_id", "author_id"][..]);
            t.foreign_key("book_id", "books", "id");
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("copies", |t| {
            t.id();
            t.big_integer("book_id");
            t.big_integer("branch_id");
            t.string("barcode").limit(16);
            t.string("status").limit(8).default("shelf");
            t.timestamp("acquired_at");
            t.unique("barcode");
            t.foreign_key("book_id", "books", "id");
            t.foreign_key("branch_id", "branches", "id");
            t.check("chk_copies_status", "status IN ('shelf','loaned','lost')");
        });
        s.create_table("members", |t| {
            t.id();
            t.string("card_no").limit(16);
            t.string("name").limit(128);
            t.string("email").limit(128).null();
            t.date("joined_on");
            t.decimal("balance", 10, 2).default(0);
            t.boolean("active").default(true);
            t.integer("lock_version").default(0);
            t.unique("card_no");
        });
        s.create_table("loans", |t| {
            t.id();
            t.big_integer("copy_id");
            t.big_integer("member_id");
            t.timestamp("loaned_at");
            t.date("due_on");
            t.timestamp("returned_at").null();
            t.decimal("fine", 8, 2).default(0);
            t.foreign_key("copy_id", "copies", "id");
            t.foreign_key("member_id", "members", "id");
        });
        s.create_table("holds", |t| {
            t.id();
            t.big_integer("book_id");
            t.big_integer("member_id");
            t.timestamp("placed_at");
            t.unique(&["book_id", "member_id"][..]).name("ux_holds");
            t.foreign_key("book_id", "books", "id");
            t.foreign_key("member_id", "members", "id");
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
    pub opened_on: Date,
}

#[model]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub born_year: Option<i32>,
}

#[model]
#[has_many(copies: Copy)]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
    pub title: String,
    pub published_on: Option<Date>,
    pub copies_count: i32,
    pub loans_count: i32,
    #[lock_version]
    pub lock_version: i32,
}

#[model(primary_key = (book_id, author_id))]
pub struct Authorship {
    pub book_id: Id<Book>,
    pub author_id: Id<Author>,
    pub position: i32,
}

#[model]
#[belongs_to(book: Book)]
#[belongs_to(branch: Branch)]
pub struct Copy {
    pub id: Id<Copy>,
    pub book_id: Id<Book>,
    pub branch_id: Id<Branch>,
    pub barcode: String,
    pub status: String,
    pub acquired_at: Timestamp,
}

#[model]
#[has_many(loans: Loan)]
pub struct Member {
    pub id: Id<Member>,
    pub card_no: String,
    pub name: String,
    pub email: Option<String>,
    pub joined_on: Date,
    pub balance: Decimal,
    pub active: bool,
    #[lock_version]
    pub lock_version: i32,
}

#[model]
#[belongs_to(member: Member)]
#[belongs_to(copy: Copy)]
pub struct Loan {
    pub id: Id<Loan>,
    pub copy_id: Id<Copy>,
    pub member_id: Id<Member>,
    pub loaned_at: Timestamp,
    pub due_on: Date,
    pub returned_at: Option<Timestamp>,
    pub fine: Decimal,
}

#[model]
pub struct Hold {
    pub id: Id<Hold>,
    pub book_id: Id<Book>,
    pub member_id: Id<Member>,
    pub placed_at: Timestamp,
}
