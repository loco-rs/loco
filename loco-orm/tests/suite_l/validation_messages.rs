//! What a failed create reports: every message, in declaration order with the missing parents first, under
//! the names Rails uses; and a required column may be set by a callback, up to the `INSERT`.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "vmsg_writers")]
pub struct VmsgWriter {
    pub id: Id<VmsgWriter>,
    pub name: String,
}

#[model(table_name = "vmsg_books")]
#[belongs_to(writer: VmsgWriter, required)]
pub struct VmsgBook {
    pub id: Id<VmsgBook>,
    #[validate(presence, length(minimum = 3))]
    pub title: String,
    #[validate(uniqueness)]
    pub writer_id: Id<VmsgWriter>,
    pub slug: String,
}

/// The same table, the relation not declared `required`.
#[model(table_name = "vmsg_books")]
#[belongs_to(writer: VmsgWriter)]
pub struct VmsgPlain {
    pub id: Id<VmsgPlain>,
    pub title: String,
    pub writer_id: Id<VmsgWriter>,
    pub slug: String,
}

#[model(table_name = "vmsg_books", callbacks)]
#[belongs_to(writer: VmsgWriter, required)]
pub struct VmsgFilled {
    pub id: Id<VmsgFilled>,
    #[validate(presence)]
    pub title: String,
    pub writer_id: Id<VmsgWriter>,
    pub slug: String,
}

impl Callbacks for VmsgFilled {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|draft| {
                if !draft.is_set(Self::title) {
                    draft.set(Self::title, "untitled");
                }
                Ok(())
            })
            .before_create(|draft| {
                if draft.get(Self::title).as_deref() != Some("no slug") {
                    draft.set(Self::slug, "from-callback");
                }
                Ok(())
            });
    }
}

#[model(table_name = "vmsg_pictures")]
pub struct VmsgPicture {
    pub id: Id<VmsgPicture>,
    #[validate(presence)]
    pub name: String,
    #[polymorphic(VmsgWriter, VmsgBook, required)]
    pub owner: VmsgPictureOwner,
    #[validate(presence)]
    pub caption: String,
}

#[model(table_name = "vmsg_plans")]
pub struct VmsgPlan {
    pub id: Id<VmsgPlan>,
    #[validate(inclusion(["free", "paid"], message = "%{value} is not sold", on = create))]
    pub tier: String,
    #[validate(exclusion([0, 13], message = "is reserved"))]
    pub seats: i32,
    #[validate(inclusion(1..=9))]
    pub level: i32,
}

#[test]
fn inclusion_takes_its_list_first() {
    let plan = VmsgPlan::new()
        .set(VmsgPlan::tier, "gold")
        .set(VmsgPlan::seats, 13)
        .set(VmsgPlan::level, 10);
    assert_eq!(
        plan.validate().unwrap_err().full_messages(),
        [
            "Tier gold is not sold",
            "Seats is reserved",
            "Level is not included in the list"
        ]
    );
}

async fn databases(name: &str) -> Vec<Db> {
    let mut all = vec![sqlite().await];
    all.extend(pg(name).await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY AUTOINCREMENT"
        } else {
            "bigserial PRIMARY KEY"
        };
        for table in [
            "writers (id PK, name text NOT NULL)",
            "books (id PK, title text NOT NULL, writer_id bigint NOT NULL, slug text NOT NULL)",
            "pictures (id PK, name text NOT NULL, owner_type text NOT NULL, owner_id bigint NOT NULL, caption text NOT NULL)",
        ] {
            raw::execute(&format!("CREATE TABLE vmsg_{}", table.replace("PK", pk)))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    all
}

async fn writer(db: &Db) -> VmsgWriter {
    VmsgWriter::new()
        .set(VmsgWriter::name, "w")
        .create()
        .on(db)
        .await
        .unwrap()
}

fn messages<T: std::fmt::Debug>(result: Result<T>) -> Vec<String> {
    match result {
        Err(Error::Validation(errors)) => errors.full_messages(),
        other => panic!("not a validation failure: {other:?}"),
    }
}

#[tokio::test]
async fn an_empty_create_reports_everything_the_parent_first() {
    for db in databases("vmsg_empty").await {
        assert_eq!(
            messages(VmsgBook::new().create().on(&db).await),
            [
                "Writer must exist",
                "Title can't be blank",
                "Title is too short (minimum is 3 characters)",
                "Slug can't be blank",
            ]
        );
        assert_eq!(
            messages(VmsgPlain::new().create().on(&db).await),
            [
                "Writer must exist",
                "Title can't be blank",
                "Slug can't be blank"
            ]
        );
        assert_eq!(
            messages(VmsgPlain::new().insert().on(&db).await),
            [
                "Writer must exist",
                "Title can't be blank",
                "Slug can't be blank"
            ]
        );
    }
}

#[tokio::test]
async fn a_missing_parent_and_a_failed_rule_are_both_reported() {
    for db in databases("vmsg_both").await {
        let book = VmsgBook::new()
            .set(VmsgBook::title, "ab")
            .set(VmsgBook::slug, "s");
        let missing = [
            "Writer must exist",
            "Title is too short (minimum is 3 characters)",
        ];
        assert_eq!(messages(book.clone().create().on(&db).await), missing);
        let unknown = book.set(VmsgBook::writer_id, Id::new(99));
        assert_eq!(messages(unknown.create().on(&db).await), missing);
    }
}

#[tokio::test]
async fn an_id_is_named_without_its_suffix() {
    for db in databases("vmsg_taken").await {
        let writer = writer(&db).await;
        let book = VmsgBook::new()
            .set(VmsgBook::title, "abc")
            .set(VmsgBook::slug, "s")
            .set(VmsgBook::writer, &writer);
        book.clone().create().on(&db).await.unwrap();
        assert_eq!(
            messages(book.create().on(&db).await),
            ["Writer has already been taken"]
        );
    }
}

#[tokio::test]
async fn a_required_polymorphic_reference_is_reported_at_its_field() {
    for db in databases("vmsg_poly").await {
        assert_eq!(
            messages(VmsgPicture::new().create().on(&db).await),
            [
                "Name can't be blank",
                "Owner must exist",
                "Caption can't be blank"
            ]
        );
    }
}

#[tokio::test]
async fn a_callback_may_set_a_required_column() {
    for db in databases("vmsg_filled").await {
        let writer = writer(&db).await;
        let made = VmsgFilled::new()
            .set(VmsgFilled::writer, &writer)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            (made.title.as_str(), made.slug.as_str()),
            ("untitled", "from-callback")
        );
        // A column no callback set is still reported, before the database refuses the row.
        let unset = VmsgFilled::new()
            .set(VmsgFilled::writer, &writer)
            .set(VmsgFilled::title, "no slug");
        assert_eq!(
            messages(unset.create().on(&db).await),
            ["Slug can't be blank"]
        );
        // A failed rule does not name a column a later callback would have set.
        assert_eq!(
            messages(VmsgFilled::new().create().on(&db).await),
            ["Writer must exist"]
        );
    }
}

#[tokio::test]
async fn a_skipped_validation_still_names_the_unset_columns() {
    for db in databases("vmsg_skipped").await {
        let made = VmsgBook::new().skip_validation().create().on(&db).await;
        assert_eq!(
            messages(made),
            [
                "Writer must exist",
                "Title can't be blank",
                "Slug can't be blank"
            ]
        );
    }
}

#[test]
fn every_form_of_a_failure_names_its_attribute_as_rails_does() {
    use loco_orm::error::{ErrorKind, ValidationErrors};
    use loco_orm::Error;
    let expected = [
        ("title", "Title is invalid"),
        ("author_id", "Author is invalid"),
        ("id", "Id is invalid"),
        ("priceEstimate", "Price estimate is invalid"),
        ("_hidden", "Hidden is invalid"),
        ("élan", "Élan is invalid"),
        ("ship.first_name", "Ship first name is invalid"),
        ("references[1].base", "References[1] is invalid"),
        ("base", "is invalid"),
        ("", " is invalid"),
    ];
    let mut errors = ValidationErrors::new();
    for (name, full) in expected {
        errors.add_kind_named(name, ErrorKind::Invalid);
        assert_eq!(
            ValidationErrors::full_message_named(name, "is invalid"),
            full
        );
    }
    let full = expected.map(|(_, full)| full);
    assert_eq!(errors.full_messages(), full);

    // Given to an empty set, or to one with an entry of its own.
    let mut taken = ValidationErrors::new();
    taken.append(errors.clone());
    assert_eq!(taken, errors);
    let mut joined = ValidationErrors::new();
    joined.add_kind(VmsgBook::title, ErrorKind::TooShort { count: 3 });
    joined.append(errors.clone());
    assert_eq!(
        joined.full_messages()[..2],
        [
            "Title is too short (minimum is 3 characters)",
            "Title is invalid"
        ]
    );
    assert_eq!(
        Error::Validation(errors).to_string(),
        format!("Validation failed: {}", full.join(", "))
    );
}
